//! All OpenCV buffers and camera handles stay on the thread that owns them.
use anyhow::{ensure, Context, Result};
use std::{ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn webcam_open() -> *mut c_void;
    fn webcam_close(camera: *mut c_void);
    fn webcam_read(camera: *mut c_void, w: *mut i32, h: *mut i32) -> *const u8;
    fn webcam_resize(
        data: *const u8,
        w: i32,
        h: i32,
        nw: i32,
        nh: i32,
        flip: bool,
        dst: *mut u8,
    ) -> bool;
    fn webcam_jpeg(data: *const u8, w: i32, h: i32, dst: *mut u8, capacity: usize) -> usize;
    fn webcam_pose(xy: *const f64, w: i32, h: i32, angles: *mut f64) -> bool;
}

pub struct Camera(NonNull<c_void>);

impl Camera {
    pub fn open() -> Result<Self> {
        // SAFETY: the C++ constructor returns a unique handle or null on failure.
        let handle = unsafe { webcam_open() };
        Ok(Self(NonNull::new(handle).context("camera unavailable")?))
    }

    pub fn read(&mut self, id: u64) -> Result<Frame> {
        let (mut w, mut h) = (0, 0);
        // SAFETY: the camera is live and exclusively borrowed for this read.
        let data = unsafe { webcam_read(self.0.as_ptr(), &mut w, &mut h) };
        ensure!(
            !data.is_null() && (1..=8192).contains(&w) && (1..=8192).contains(&h),
            "camera read failed"
        );
        // SAFETY: webcam_read guarantees contiguous RGB8 until next read. Copy before releasing the borrow.
        let rgb = unsafe { std::slice::from_raw_parts(data, (3 * w * h) as usize) }.to_vec();
        Ok(Frame { id, w, h, rgb })
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: unique handle from webcam_open, released once on its owner thread.
        unsafe { webcam_close(self.0.as_ptr()) }
    }
}

pub struct Frame {
    pub id: u64,
    w: i32,
    h: i32,
    rgb: Vec<u8>,
}

impl Frame {
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    #[cfg(test)]
    pub fn sample(w: i32, h: i32, rgb: Vec<u8>) -> Self {
        assert!((1..=8192).contains(&w) && (1..=8192).contains(&h));
        assert_eq!(rgb.len(), (3 * w * h) as usize);
        Self { id: 42, w, h, rgb }
    }

    pub fn resize(&self, w: usize, h: usize, flip: bool) -> Result<Vec<u8>> {
        ensure!((1..=640).contains(&w) && (1..=640).contains(&h));
        let mut data = vec![0; 3 * w * h];
        // SAFETY: separate contiguous RGB buffers with dimensions specified in pixels.
        ensure!(
            unsafe {
                webcam_resize(
                    self.rgb.as_ptr(),
                    self.w,
                    self.h,
                    w as i32,
                    h as i32,
                    flip,
                    data.as_mut_ptr(),
                )
            },
            "resize failed"
        );
        Ok(data)
    }

    pub fn jpeg(&self) -> Result<Vec<u8>> {
        let mut dst = vec![0; 640 * 640 * 3];
        // SAFETY: encoder checks capacity before copying and holds no references afterwards.
        let len = unsafe {
            webcam_jpeg(
                self.rgb.as_ptr(),
                self.w,
                self.h,
                dst.as_mut_ptr(),
                dst.len(),
            )
        };
        ensure!(len > 0 && len <= dst.len(), "JPEG encode failed");
        dst.truncate(len);
        Ok(dst)
    }
}

pub fn pose(points: &[[f64; 2]; 6], w: i32, h: i32) -> Option<[f64; 2]> {
    let mut angles = [0.; 2];
    // SAFETY: 12 contiguous doubles in, 2 doubles out. The shim catches OpenCV exceptions.
    unsafe { webcam_pose(points.as_ptr().cast(), w, h, angles.as_mut_ptr()) }.then_some(angles)
}
