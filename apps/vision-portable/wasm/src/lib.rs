use std::cell::RefCell;

use lilyco_vision_core::{crop_rgba, rgba_len, Region};

#[derive(Default)]
struct ImageState {
    size: (u32, u32),
    input: Vec<u8>,
    output: Vec<u8>,
    output_size: (u32, u32),
}

thread_local! {
    static IMAGE: RefCell<ImageState> = RefCell::new(ImageState::default());
}

#[no_mangle]
pub extern "C" fn image_allocate(width: u32, height: u32) -> *mut u8 {
    let size = (width, height);
    let Some(len) = rgba_len(size).filter(|len| (4..=16 * 1024 * 1024).contains(len)) else {
        return std::ptr::null_mut();
    };
    IMAGE.with_borrow_mut(|image| {
        image.size = size;
        image.input.resize(len, 0);
        image.output.clear();
        image.output_size = (0, 0);
        image.input.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn image_crop(x1: i32, y1: i32, x2: i32, y2: i32) -> *const u8 {
    IMAGE.with_borrow_mut(|image| {
        let Ok(region) = Region::clamped([x1, y1, x2, y2].map(i64::from), image.size) else {
            return std::ptr::null();
        };
        let Some(len) = rgba_len(region.size()) else {
            return std::ptr::null();
        };
        image.output.resize(len, 0);
        if crop_rgba(&image.input, image.size, region, &mut image.output).is_err() {
            return std::ptr::null();
        }
        image.output_size = region.size();
        image.output.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn crop_width() -> u32 {
    IMAGE.with_borrow(|image| image.output_size.0)
}

#[no_mangle]
pub extern "C" fn crop_height() -> u32 {
    IMAGE.with_borrow(|image| image.output_size.1)
}
