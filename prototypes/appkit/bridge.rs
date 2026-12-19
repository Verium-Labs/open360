#[path = "../scene.rs"]
mod scene;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn shot(index: usize, values: *mut [i32; 4]) {
    unsafe { *values = scene::SHOTS[index] }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn frame_rgba(values: *const [i32; 4], bytes: *mut u8, capacity: usize) {
    let frame = scene::render(unsafe { *values });
    assert_eq!(frame.len(), capacity);
    unsafe { bytes.copy_from_nonoverlapping(frame.as_ptr(), frame.len()) }
}
