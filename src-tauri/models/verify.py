"""No-argument replay or compare an external JSON array, one result per frame_id."""
import json
import sys
from pathlib import Path
import numpy as np
import cv2
from recognition import Recognition, ROOT, decode, checked
from geometry import FACE, camera, estimate

BASE = ROOT/'golden_test'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def compare(a,b):
    label = str(a['frame_id'])
    for k in ('frame_id','width','height','face_count','objects_scanned'):
        require(a[k]==b[k],f'{label} {k}')
    for k in ('yaw','pitch','nose_offset','vertical_offset'):
        if a[k] is None:
            require(b[k] is None,f'{label} {k} expected null')
        else:
            require(b[k] is not None and abs(a[k]-b[k])<=.5,f'{label} {k}')
    for kind in ('faces','objects'):
        pool = list(b[kind])
        require(len(a[kind])==len(pool),f'{label} count {kind}')
        for x in a[kind]:
            choices = [i for i,y in enumerate(pool) if y.get('class_id')==x.get('class_id')]
            require(choices,f'{label} class mismatch')
            i=min(choices,key=lambda i:np.linalg.norm(np.subtract(x['rect'],pool[i]['rect'])))
            y=pool.pop(i)
            require(abs(x['score']-y['score'])<=.005,f'{label} score')
            for k in ('rect','kpts') if kind=='faces' else ('rect',):
                v=np.asarray(y[k])
                require(v.shape==np.shape(x[k]) and np.all((v>=0)&(v<=1)),f'{label} {k}')
                require(np.max(abs(v-x[k]))<=2/min(a['width'],a['height']),f'{label} {k}')


def extra_tests(net):
    points=cv2.projectPoints(FACE,np.zeros(3),np.array([0.,0.,1700.]),camera(640,480),None)[0].reshape(6,2)
    require(max(abs(estimate(points,640,480)[0]))<=.01,'PnP')
    for k,score,accepted in [(67,.20,True),(67,.19,False),(63,.34,False),(73,.35,True),(0,.35,True)]:
        raw=np.zeros((1,84,3),np.float32)
        raw[0,:4,:]=np.array([300,300,80,80])[:,None]
        raw[0,4+k,:]=score
        raw[0,0,2]=np.nan
        result=decode(raw,(640,480,0,0,1),net.labels)
        require(len(result)==int(accepted) and (not result or result[0][2]==k),'class or NMS')
    try:
        checked(ROOT/'models/model.json','0'*64)
    except ValueError:
        pass
    else:
        raise ValueError('SHA check')
    net.mode='fast'
    net.every=2
    raw={}
    rgb=cv2.cvtColor(cv2.imread(str(BASE/'frames/front.png')),cv2.COLOR_BGR2RGB)
    result=net.infer(rgb,1,raw=raw)
    require(not result['objects_scanned'] and set(raw)=={'pose6'},'fast / skip')
    raw={}
    net.infer(np.zeros_like(rgb),2,raw=raw)
    require(set(raw)=={'pose6','pose6_flip','objects'},'fast / fallback')


if __name__=='__main__':
    cases=json.loads((BASE/'expected_results.json').read_text())
    if len(sys.argv)>1:
        results=json.loads(Path(sys.argv[1]).read_text(encoding='utf-8-sig'))
        rows={r['frame_id']:r for r in results}
        require(len(rows)==len(results)==len(cases),'Missing or duplicate frame_id')
        for case in cases:
            ref=case['result']
            compare(ref,rows[ref['frame_id']])
    else:
        net=Recognition()
        for case in cases:
            ref=case['result']
            raw={}
            pic=cv2.imdecode(np.fromfile(BASE/case['image'],dtype=np.uint8),cv2.IMREAD_COLOR)
            result=net.infer(cv2.cvtColor(pic,cv2.COLOR_BGR2RGB),ref['frame_id'],raw=raw)
            compare(ref,result)
            require(raw.keys()==case['raw'].keys(),'Raw keys')
            for k,v in raw.items():
                np.testing.assert_allclose(v,np.load(BASE/case['raw'][k],allow_pickle=False),rtol=.001,atol=.01)
        extra_tests(net)
    print('OK:',len(cases),'frames')
