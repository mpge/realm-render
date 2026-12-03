# Realm Render

<h3 align="center">Draw a 2D game in a native window or render the same frame to a PNG.</h3>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> &nbsp;·&nbsp;
  <a href="src/frame.rs"><b>Frame API</b></a> &nbsp;·&nbsp;
  <a href="tests/offscreen.rs"><b>Tests</b></a>
</p>

```rust
use realm_render::{Error, render_to_png};

fn main() -> Result<(), Error> {
    render_to_png(320, 180, |frame| {
        frame.clear([0.08, 0.18, 0.16, 1.0]);
        frame.circle([160.0, 90.0], 18.0, [0.95, 0.65, 0.22, 1.0]);
        frame.hud().text([8.0, 8.0], 2.0, [1.0; 4], "Spawn");
    }, "spawn.png")
}
```

## What is Realm Render?

Realm Render is a standalone Rust library for drawing 2D games with wgpu and winit. It batches shapes, sprites, and bitmap text into world and HUD layers, collects keyboard and mouse input, and can render a frame directly to a PNG.

<table>
<tr>
<td width="63%" valign="middle">

### Keep the HUD still

Set a `Camera2d` on the frame to pan or zoom the world. Commands on `frame.hud()` use screen pixels and draw last, so a label stays in the corner as the camera moves. [Frame and layer API](src/frame.rs)

</td>
<td width="37%" align="center">

<img src="docs/spawn.png" alt="The sample frame shows a gold circle in the world and the Spawn label at the upper left." width="320">

</td>
</tr>
<tr>
<td width="37%" align="center">

<code>click at screen pixel</code><br>
<code>↓ screen_to_world</code><br>
<code>world coordinate</code>

</td>
<td width="63%" valign="middle">

### Pick a point in the world

Read keyboard edges, typed text and mouse clicks in `Game2d::update`. A click carries its screen position, which `screen_to_world` converts using the camera you drew with. [Input state](src/input.rs)

</td>
</tr>
<tr>
<td width="63%" valign="middle">

### Capture one frame

Pass a drawing closure and a path to `render_to_png`. It uses an offscreen GPU target and writes the completed RGBA image without opening a window. [Offscreen rendering](src/offscreen.rs)

</td>
<td width="37%" align="center">

<code>draw → GPU target</code><br>
<code>readback → PNG</code>

</td>
</tr>
</table>

## Features

<table>
<tr>
<td width="33%" valign="top">

**Geometry**

- Rectangles and circles
- Lines with a width

</td>
<td width="33%" valign="top">

**Sprites**

- RGBA or PNG texture input
- Ordered, batched draws

</td>
<td width="33%" valign="top">

**Text**

- Printable Basic Latin glyphs
- Bitmap scale and colour

</td>
</tr>
<tr>
<td width="33%" valign="top">

**Camera**

- Orthographic pan and zoom
- World and screen conversion

</td>
<td width="33%" valign="top">

**Input**

- Pressed, held and released states
- Text, clicks and scroll deltas

</td>
<td width="33%" valign="top">

**Output**

- Native window via `Game2d`
- Offscreen PNG and screen-space HUD

</td>
</tr>
</table>

## Built with

<img src="https://img.shields.io/badge/Rust-294B46?style=for-the-badge&amp;logo=rust&amp;logoColor=white" alt="Rust">

wgpu and WGSL draw the frame. winit supplies window events, glam supplies vectors and font8x8 supplies the bitmap glyphs.

## Quick start

With Rust 1.99 or newer and Cargo, add the crate to an existing Rust project.

```sh
cargo add --git https://github.com/mpge/realm-render realm-render
```

Use a machine with a compatible wgpu adapter. Put the example in `src/main.rs` and run `cargo run` to write `spawn.png` in the working directory. The [windowed example](src/lib.rs) draws through `Game2d`.

## Learn more

| Topic | Reference |
| --- | --- |
| Drawing | [Textures](src/texture.rs) · [Camera](src/camera.rs) · [WGSL shader](src/shaders/draw.wgsl) |
| Output | [Window runner](src/window.rs) · [Offscreen pixel tests](tests/offscreen.rs) |

## License

[MIT License](LICENSE), copyright © 2026 Matthew Gros.

Realm is an independent project and is not affiliated with or endorsed by Laravel Holdings Inc.
