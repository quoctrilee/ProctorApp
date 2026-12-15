import cv2
import numpy as np

# X right, Y down, Z away from camera. The nose is closest.
FACE = np.array([[0,0,0],[0,330,65],[-225,-170,135],[225,-170,135],
                 [-150,150,125],[150,150,125]], np.float64)
AXES = np.array([[85,0,0],[0,85,0],[0,0,-180]], np.float64)
def camera(w,h):
    return np.array([[w,0,(w-1)/2],[0,w,(h-1)/2],[0,0,1]],np.float64)


def estimate(pts,w,h):
    pts = np.ascontiguousarray(pts,dtype=np.float64)
    if pts.shape!=(6,2) or not np.isfinite(pts).all():
        return None
    span = np.linalg.norm(pts[2]-pts[3])
    if span<30 or pts[2,0]>=pts[3,0] or np.any(pts<0) or np.any(pts>=[w,h]):
        return None
    K = camera(w,h)
    try:
        ok,r,t = cv2.solvePnP(FACE,pts,K,None,flags=cv2.SOLVEPNP_SQPNP)
        if not ok:
            return None
        r,t = cv2.solvePnPRefineLM(FACE,pts,K,None,r,t)
        rot = cv2.Rodrigues(r)[0]
        if not np.isfinite(rot).all() or rot[2,2]<=0 or t[2,0]<=180:
            return None
        pred = cv2.projectPoints(FACE,r,t,K,None)[0].reshape(-1,2)
        err = np.linalg.norm(pred-pts,axis=1).mean()/span
        if not np.isfinite(err) or err>.16:
            return None
        pitch,yaw,roll = cv2.RQDecomp3x3(rot)[0]
        axis = cv2.projectPoints(AXES,r,t,K,None)[0].reshape(-1,2)
        # Signs refer to the mirrored preview: right and up are positive.
        angles = np.array([-yaw,-pitch])
        if not np.isfinite(angles).all() or abs(roll)>75:
            return None
        return angles,axis.astype(int)
    except cv2.error:
        return None


def nose_offset(pts):
    """Signed projection on the eye line in percent of outer eye span."""
    nose,chin,left,right,ml,mr = pts
    eye = right-left
    span = np.linalg.norm(eye)
    if not np.isfinite(pts).all() or span<30 or eye[0]<=0 or mr[0]<=ml[0]:
        return None
    mid = (left+right)/2
    down = np.array([-eye[1],eye[0]])/span
    if not (0 < (nose-mid)@down < (chin-mid)@down):
        return None
    value = float(100*((nose-mid)@eye)/(span*span))
    return value if abs(value)<110 else None


def vertical_offset(pts):
    """Nose height along the eye-line normal, relative to eye-to-mouth distance."""
    nose,chin,left,right,ml,mr = pts
    eye = right-left
    span = np.linalg.norm(eye)
    if not np.isfinite(pts).all() or span<30 or eye[0]<=0 or mr[0]<=ml[0]:
        return None
    down = np.array([-eye[1],eye[0]])/span
    mid = (left+right)/2
    height = float(((ml+mr)/2-mid)@down)
    if not max(16,.22*span)<height<min(1.6*span,(chin-mid)@down):
        return None
    value = float(-100*((nose-mid)@down)/height)
    return value if -130<value<35 else None


