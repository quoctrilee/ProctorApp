"""RGB frame in, JSON-compatible values out. No camera, UI, scoring or disk writes."""
import hashlib
import json
from pathlib import Path

import cv2
import numpy as np
import onnxruntime as ort
from geometry import estimate, nose_offset, vertical_offset

ROOT = Path(__file__).resolve().parent


def checked(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f'SHA-256 mismatch: {path.name}')
    return data


def preprocess(rgb):
    h,w = rgb.shape[:2]
    scale = 640/max(w,h)
    nw,nh = max(1,round(w*scale)),max(1,round(h*scale))
    x,y = (640-nw)//2,(640-nh)//2
    canvas = np.full((640,640,3),114,np.uint8)
    canvas[y:y+nh,x:x+nw] = cv2.resize(rgb,(nw,nh),interpolation=cv2.INTER_LINEAR)
    return cv2.dnn.blobFromImage(canvas,1/255.,swapRB=False), (w,h,x,y,scale)


def decode(raw, transform, labels=None, face_conf=.25, phone_conf=.20, object_conf=.35):
    w,h,x,y,s = transform
    rows = raw[0].T
    rows = rows[np.isfinite(rows).all(axis=1) & (rows[:,2]>0) & (rows[:,3]>0)]
    classes = rows[:,4:].argmax(1) if labels is not None else None
    found = []
    for k in ([0] if labels is None else [i for i in (0,67,73,63) if labels[i]['enabled']]):
        if labels is None:
            selected = rows[rows[:,4]>=face_conf]
        else:
            limit = phone_conf if labels[k]['is_phone'] else object_conf
            selected = rows[(classes==k) & (rows[:,4+k]>=limit)]
        if not len(selected):
            continue
        scores = selected[:,4+k]
        boxes = selected[:,:4].copy()
        boxes[:,:2] -= boxes[:,2:]/2
        keep = cv2.dnn.NMSBoxes(boxes.tolist(),scores.tolist(),0.,.70 if labels is None else .50)
        for i in np.asarray(keep).flatten():
            a,b,c,d = boxes[i]
            xy = (np.array([[a,b],[a+c,b+d]])-[x,y])/s
            xy = np.clip(xy,0,[w-1,h-1])
            box = (xy if labels is None else xy.round()).astype(int)
            if np.any(box[1]<=box[0]):
                continue
            extra = (selected[i,5:].reshape(6,2)-[x,y])/s if labels is None else k
            found.append((box,float(scores[i]),extra))
    return found


def restore(face,w):
    box,score,pts = face
    b = box.copy()
    b[:,0] = w-1-box[::-1,0]
    q = pts[[0,1,3,2,5,4]].copy()
    q[:,0] = w-1-q[:,0]
    return b,score,q


def merge(first,other,w,h):
    if not first:
        return other
    used = set()
    result = []
    for box,score,pts in first:
        choices = []
        for i,(b,_,_) in enumerate(other):
            if i in used:
                continue
            inter = np.maximum(0,np.minimum(box[1],b[1])-np.maximum(box[0],b[0])).prod()
            iou = inter/((box[1]-box[0]).prod()+(b[1]-b[0]).prod()-inter)
            if iou>=.6:
                choices.append((iou,i))
        if choices:
            _,i = max(choices)
            used.add(i)
            b,second,q = other[i]
            fused = (pts+q)/2
            if estimate(fused,w,h) is not None:
                pts,score = fused,(score+second)/2
            elif estimate(pts,w,h) is None and estimate(q,w,h) is not None:
                box,score,pts = b,second,q
        result.append((box,score,pts))
    return result


class Recognition:
    def __init__(self, models=ROOT/'models', mode='mirror-check', face_conf=.25, phone_conf=.20,
                 object_conf=.35, object_every=1):
        if mode not in ('fast','mirror-check') or type(object_every)!=int or object_every<1:
            raise ValueError('Invalid mode or object_every')
        if not all(.001<=c<=.999 for c in (face_conf,phone_conf,object_conf)):
            raise ValueError('Invalid confidence')
        self.mode,self.every = mode,object_every
        self.conf = dict(face_conf=face_conf,phone_conf=phone_conf,object_conf=object_conf)
        models = Path(models)
        spec = json.loads((models/'model.json').read_text(encoding='utf8'))['models']
        obj = spec['objects']
        self.labels = json.loads(checked(models/obj['labels'],obj['labels_sha256']))
        if [v['id'] for v in self.labels]!=list(range(80)):
            raise ValueError('Unexpected label order')
        options = ort.SessionOptions()
        options.intra_op_num_threads = 4
        self.sessions = {}
        for name,channels in [('pose6',17),('objects',84)]:
            m = spec[name]
            session = ort.InferenceSession(checked(models/m['file'],m['sha256']),options,
                                           providers=['CPUExecutionProvider'])
            for nodes,key,shape in [(session.get_inputs(),'input',[1,3,640,640]),
                                    (session.get_outputs(),'output',[1,channels,8400])]:
                if len(nodes)!=1 or nodes[0].name!=m[key]['name'] or nodes[0].shape!=shape or m[key]['shape']!=shape or nodes[0].type!='tensor(float)':
                    raise ValueError(f'Invalid {name} {key}')
            self.sessions[name] = session

    def infer(self, rgb, frame_id, *, raw=None, index=None):
        if rgb.dtype!=np.uint8 or rgb.ndim!=3 or rgb.shape[2]!=3 or not rgb.size:
            raise ValueError('Expected RGB uint8 HWC')
        if type(frame_id)!=int or frame_id<0 or (index is not None and (type(index)!=int or index<0)):
            raise ValueError('Expected unsigned frame_id and index')
        blob,transform = preprocess(rgb)
        w,h = transform[:2]
        def run(name,tag,images):
            output = self.sessions[name].run(['output0'],{'images':images})[0]
            if raw is not None:
                raw[tag] = output
            return decode(output,transform,self.labels if name=='objects' else None,**self.conf)
        faces = run('pose6','pose6',blob)
        if self.mode=='mirror-check' or not faces:
            flipped,_ = preprocess(cv2.flip(rgb,1))
            other = [restore(f,w) for f in run('pose6','pose6_flip',flipped)]
            faces = merge(faces,other,w,h)
        scanned = (frame_id if index is None else index)%self.every==0
        objects = run('objects','objects',blob) if scanned else []
        def norm(xy):
            return (np.clip(xy,0,[w-1,h-1])/[w,h]).tolist()
        def rect(box):
            return sum(norm(box),[])
        result = dict(frame_id=frame_id,width=w,height=h,face_count=len(faces),
            faces=[dict(rect=rect(b),score=s,kpts=norm(p)) for b,s,p in faces],
            yaw=None,pitch=None,nose_offset=None,vertical_offset=None,
            objects_scanned=scanned,objects=[dict(class_id=k,name=self.labels[k]['name'],score=s,
                rect=rect(b)) for b,s,k in objects])
        if len(faces)==1:
            pts = faces[0][2]
            pose = estimate(pts,w,h)
            if pose is not None:
                result['yaw'],result['pitch'] = pose[0].tolist()
            result.update(nose_offset=nose_offset(pts),vertical_offset=vertical_offset(pts))
        return result


if __name__=='__main__':
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument('image',type=Path)
    parser.add_argument('--frame-id',type=int,default=0)
    parser.add_argument('--mode',choices=['fast','mirror-check'],default='mirror-check')
    opts = parser.parse_args()
    frame = cv2.imdecode(np.fromfile(opts.image,np.uint8),cv2.IMREAD_COLOR)
    if frame is None:
        parser.error('Cannot decode image')
    print(json.dumps(Recognition(mode=opts.mode).infer(cv2.cvtColor(frame,cv2.COLOR_BGR2RGB),
                                                   opts.frame_id),allow_nan=False))
