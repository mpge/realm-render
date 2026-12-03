use std::{fs::File, io::BufReader};

use font8x8::{BASIC_FONTS, UnicodeFonts};
use realm_render::{Camera2d, Error, Texture, render_to_png};

#[test]
fn renders_world_and_hud_to_a_padded_transparent_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.png");
    std::fs::write(&path, b"previous frame").unwrap();
    let sprite = Texture::from_rgba(
        2,
        2,
        [
            0, 0, 255, 255, 255, 0, 0, 128, 255, 255, 255, 255, 0, 255, 0, 255,
        ],
    )
    .unwrap();
    let result = render_to_png(
        67,
        33,
        |frame| {
            assert_eq!(frame.size(), [67, 33]);
            frame.clear([0.0; 4]);
            let mut camera = Camera2d::default();
            camera.pan([10.0, 5.0]);
            camera.set_zoom(2.0);
            frame.set_camera(&camera);
            frame.hud().rect([2.0; 2], [4.0; 2], [0.0, 0.0, 1.0, 1.0]);
            frame.rect([10.0, 5.0], [8.0; 2], [0.0, 1.0, 0.0, 1.0]);
            frame.line([21.0, 9.0], [29.0, 9.0], 2.0, [1.0, 0.0, 0.0, 1.0]);
            frame.circle([29.0, 15.0], 3.0, [1.0, 1.0, 0.0, 1.0]);
            frame.sprite(&sprite, [33.0, 6.0], [4.0; 2]);
            frame.hud().text([54.0, 18.0], 1.0, [1.0; 4], "A");
            frame.hud().rect([66.0, 32.0], [1.0; 2], [1.0; 4]);
        },
        &path,
    );
    if let Err(Error::Adapter(wgpu::RequestAdapterError::NotFound { .. })) = &result {
        eprintln!("Skipping pixel assertions: no compatible headless graphics adapter.");
        return;
    }
    result.unwrap();

    let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (67, 33, png::ColorType::Rgba)
    );
    let pixel = |x: usize, y: usize| pixels.as_chunks::<4>().0[y * 67 + x];
    assert_eq!(pixel(0, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(3, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(15, 15), [0, 255, 0, 255]);
    assert_eq!(pixel(16, 15), [0; 4]);
    assert_eq!(pixel(25, 8), [255, 0, 0, 255]);
    assert_eq!(pixel(25, 10), [0; 4]);
    assert_eq!(pixel(38, 20), [255, 255, 0, 255]);
    assert_eq!(pixel(32, 14), [0; 4]);
    assert_eq!(pixel(46, 2), [0, 0, 255, 255]);
    let [r, g, b, a] = pixel(53, 2);
    assert!(r >= 254);
    assert_eq!([g, b, a], [0, 0, 128]);
    assert_eq!(pixel(46, 9), [255; 4]);
    assert_eq!(pixel(53, 9), [0, 255, 0, 255]);
    for (y, bits) in BASIC_FONTS.get('A').unwrap().into_iter().enumerate() {
        for x in 0..8 {
            let value = if bits & (1 << x) != 0 { 255 } else { 0 };
            assert_eq!(pixel(54 + x, 18 + y), [value; 4]);
        }
    }
    assert_eq!(pixel(66, 32), [255; 4]);
}

#[test]
fn zero_extent_fails_before_drawing_or_replacing_output() {
    let output = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(output.path(), b"existing").unwrap();
    let result = render_to_png(0, 10, |_| panic!("unexpected draw"), output.path());
    assert!(matches!(result, Err(Error::InvalidDimensions)));
    assert_eq!(std::fs::read(output.path()).unwrap(), b"existing");
}
