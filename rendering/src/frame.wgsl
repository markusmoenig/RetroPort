struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var nearest_sampler: sampler;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> VertexOutput {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    let position = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return VertexOutput(vec4<f32>(position, 0.0, 1.0), uv);
}

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(screen, nearest_sampler, input.uv).rgb, 1.0);
}
