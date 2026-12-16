import { Camera, Mic, Monitor, Usb, AppWindow, Keyboard, Clipboard, Shield, Clock, Laptop } from 'lucide-react'

export const groups = [
  ['Camera và âm thanh', [
    ['webcam_enabled', 'Webcam', 'Phát hiện người và vật thể trong khung hình.', Camera],
    ['enable_microphone', 'Micro', 'Phát hiện tiếng nói và lưu clip trên máy.', Mic],
  ]],
  ['Thiết bị và hệ thống', [
    ['monitor_guard', 'Màn hình phụ', 'Kiểm tra trước khi thi và ghi nhận màn hình mới.', Monitor],
    ['usb_guard', 'Thiết bị USB', 'Ghi nhận khi cắm hoặc rút thiết bị.', Usb],
    ['block_processes', 'Ứng dụng bị cấm', 'Kiểm tra trước và trong khi thi.', AppWindow],
    ['vm_detect', 'Máy ảo', 'Kiểm tra môi trường máy ảo trước khi thi.', Laptop],
    ['integrity_check', 'Đồng hồ hệ thống', 'Kiểm tra lệch giờ và ghi nhận thay đổi giờ.', Clock],
  ]],
  ['Bảo vệ cửa sổ thi', [
    ['lock_keyboard', 'Phím tắt hệ thống', 'Chặn các tổ hợp phím Windows bị hạn chế.', Keyboard],
    ['clear_clipboard', 'Bộ nhớ tạm', 'Xóa, giám sát thay đổi và chặn sao chép, dán.', Clipboard],
    ['exclude_from_capture', 'Chống chụp màn hình', 'Bảo vệ cửa sổ thi khi chụp hoặc ghi hình. Chặn Print Screen khi bật cả Phím tắt hệ thống.', Shield],
  ]],
] as const

export type Policy = Record<(typeof groups)[number][1][number][0], boolean>

const keys = groups.flatMap(([, items]) => items.map(([key]) => key))

export const defaultPolicy = Object.fromEntries(keys.map(key => [key, true])) as Policy

export function isRoomPolicy(value: unknown): value is Policy {
  return !!value && typeof value === 'object' && keys.every(key => typeof (value as Partial<Policy>)[key] === 'boolean')
}

export function matchesRoomPolicy(value: unknown, expected: Policy) {
  return isRoomPolicy(value) && keys.every(key => value[key] === expected[key])
}
