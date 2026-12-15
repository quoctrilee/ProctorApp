// Small C boundary for OpenCV's C++ APIs. No C++ exceptions may cross into Rust.
#include <opencv2/calib3d.hpp>
#include <opencv2/imgcodecs.hpp>
#include <opencv2/imgproc.hpp>
#include <opencv2/videoio.hpp>
#include <cmath>
#include <cstring>
#include <memory>

namespace {
struct Camera {
    cv::VideoCapture stream;
    cv::Mat bgr, rgb;
};
}

extern "C" Camera* webcam_open() noexcept {
    try {
        auto camera = std::make_unique<Camera>();
        if (!camera->stream.open(0, cv::CAP_MSMF)) return nullptr;
        return camera.release();
    } catch (...) { return nullptr; }
}

extern "C" void webcam_close(Camera* camera) noexcept {
    delete camera;
}

// The buffer belongs to Camera and is valid until the next read or close.
extern "C" const unsigned char* webcam_read(Camera* camera, int* width, int* height) noexcept {
    try {
        if (!camera->stream.read(camera->bgr) || camera->bgr.empty()
            || camera->bgr.type() != CV_8UC3) return nullptr;
        cv::cvtColor(camera->bgr, camera->rgb, cv::COLOR_BGR2RGB);
        cv::flip(camera->rgb, camera->rgb, 1);
        if (!camera->rgb.isContinuous()) return nullptr;
        *width = camera->rgb.cols;
        *height = camera->rgb.rows;
        return camera->rgb.data;
    } catch (...) { return nullptr; }
}

extern "C" bool webcam_resize(const unsigned char* data, int w, int h,
                              int nw, int nh, bool flip, unsigned char* dst) noexcept {
    try {
        cv::Mat image(h, w, CV_8UC3, const_cast<unsigned char*>(data)), flipped;
        if (flip) cv::flip(image, flipped, 1);
        cv::Mat resized(nh, nw, CV_8UC3, dst);
        cv::resize(flip ? flipped : image, resized, resized.size(), 0, 0, cv::INTER_LINEAR);
        return true;
    } catch (...) { return false; }
}

extern "C" size_t webcam_jpeg(const unsigned char* data, int w, int h,
                               unsigned char* dst, size_t capacity) noexcept {
    try {
        cv::Mat image(h, w, CV_8UC3, const_cast<unsigned char*>(data)), small, bgr;
        const double ratio = std::min(1., 640. / std::max(w, h));
        cv::resize(image, small, {}, ratio, ratio, cv::INTER_AREA);
        cv::cvtColor(small, bgr, cv::COLOR_RGB2BGR);
        std::vector<unsigned char> bytes;
        if (!cv::imencode(".jpg", bgr, bytes, {cv::IMWRITE_JPEG_QUALITY, 82})
            || bytes.size() > capacity) return 0;
        std::memcpy(dst, bytes.data(), bytes.size());
        return bytes.size();
    } catch (...) { return 0; }
}

// Keep the projection, pose refinement and sign convention of geometry.py.
extern "C" bool webcam_pose(const double* xy, int w, int h, double* angles) noexcept {
    try {
        static const std::vector<cv::Point3d> face = {
            {0,0,0}, {0,330,65}, {-225,-170,135}, {225,-170,135},
            {-150,150,125}, {150,150,125}
        };
        std::vector<cv::Point2d> points;
        for (int i = 0; i < 6; ++i) {
            double x = xy[2*i], y = xy[2*i+1];
            if (!(x >= 0 && x < w && y >= 0 && y < h)) return false;
            points.emplace_back(x, y);
        }
        const double span = cv::norm(points[2] - points[3]);
        if (span < 30 || points[2].x >= points[3].x) return false;
        const cv::Matx33d k(w, 0, (w-1)/2., 0, w, (h-1)/2., 0, 0, 1);
        cv::Vec3d r, t;
        if (!cv::solvePnP(face, points, k, cv::noArray(), r, t, false, cv::SOLVEPNP_SQPNP))
            return false;
        cv::solvePnPRefineLM(face, points, k, cv::noArray(), r, t);
        cv::Matx33d rotation, upper, orthogonal;
        cv::Rodrigues(r, rotation);
        if (!(rotation(2,2) > 0 && t[2] > 180)) return false;
        std::vector<cv::Point2d> projected;
        cv::projectPoints(face, r, t, k, cv::noArray(), projected);
        double err = 0;
        for (int i = 0; i < 6; ++i) err += cv::norm(projected[i] - points[i]);
        if (!(err / (6 * span) <= .16)) return false;
        auto a = cv::RQDecomp3x3(rotation, upper, orthogonal);
        if (!std::isfinite(a[0]) || !std::isfinite(a[1]) || !(std::abs(a[2]) <= 75)) return false;
        angles[0] = -a[1];
        angles[1] = -a[0];
        return true;
    } catch (...) { return false; }
}
