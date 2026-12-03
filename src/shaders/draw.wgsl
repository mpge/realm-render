struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

// Map world coordinates to clip space with an axis scale and translation.
@group(0) @binding(0) var<uniform> projection: vec4<f32>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var nearest_sampler: sampler;

@vertex
fn vertex(@location(0) position: vec2<f32>, @location(1) uv: vec2<f32>,
          @location(2) color: vec4<f32>) -> VertexOutput {
    return VertexOutput(vec4<f32>(position * projection.xy + projection.zw, 0.0, 1.0), uv, color);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(image, nearest_sampler, in.uv) * in.color;
}
