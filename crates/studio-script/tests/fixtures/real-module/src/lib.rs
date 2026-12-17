//! `decode(level)`: reads key 0 (16 bytes) and the `iv` parameter (16 bytes), decrypts the whole archive with
//! AES-128-CTR, inflates the zlib stream, and writes the result. Studio ABI, namespace `studio`.

use aes::cipher::{KeyIvInit, StreamCipher};

type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;

#[link(wasm_import_module = "studio")]
unsafe extern "C" {
    fn archive_len() -> i64;
    fn archive_read(offset: i64, ptr: *mut u8, len: i32) -> i32;
    fn key_read(i: i32, ptr: *mut u8, len: i32) -> i32;
    fn param_read(nptr: *const u8, nlen: i32, ptr: *mut u8, len: i32) -> i32;
    fn output_write(ptr: *const u8, len: i32) -> i32;
    fn fail(ptr: *const u8, len: i32);
}

fn stop(msg: &str) -> i32 {
    unsafe { fail(msg.as_ptr(), msg.len() as i32) };
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn decode(_level: i32) -> i32 {
    let mut key = [0u8; 16];
    if unsafe { key_read(0, key.as_mut_ptr(), 16) } != 16 {
        return stop("key 0 must be 16 bytes");
    }
    let mut iv = [0u8; 16];
    let name = b"iv";
    if unsafe { param_read(name.as_ptr(), 2, iv.as_mut_ptr(), 16) } != 16 {
        return stop("the iv parameter must be 16 bytes");
    }
    let len = unsafe { archive_len() };
    let Ok(len) = usize::try_from(len) else {
        return stop("no archive");
    };
    let mut data = vec![0u8; len];
    let mut at = 0usize;
    while at < len {
        let want = (len - at).min(1 << 20);
        let n = unsafe { archive_read(at as i64, data[at..].as_mut_ptr(), want as i32) };
        if n <= 0 {
            return stop("short read");
        }
        at += n as usize;
    }
    let Ok(mut cipher) = Aes128Ctr::new_from_slices(&key, &iv) else {
        return stop("bad key or iv");
    };
    cipher.apply_keystream(&mut data);
    let Ok(plain) = miniz_oxide::inflate::decompress_to_vec_zlib(&data) else {
        return stop("not a zlib stream");
    };
    for piece in plain.chunks(1 << 20) {
        unsafe { output_write(piece.as_ptr(), piece.len() as i32) };
    }
    0
}
