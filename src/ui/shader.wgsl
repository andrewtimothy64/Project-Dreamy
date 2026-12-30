struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs_main(model: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = vec4<f32>(model.position, 0.0, 1.0);
    out.color = model.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Palette dianggap sRGB; target surface juga sRGB dan GPU meng-encode
    // ulang saat menulis. Encode ke linear di sini agar tidak pudar (dobel).
    return vec4(pow(in.color.rgb, vec3(2.2)), in.color.a);
}

// --- Teks (ADR 0009): mask alpha R8 dari rasterisasi GDI, di-tint per-vertex.

struct TextVertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
}

struct TextVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
}

@group(0) @binding(0) var glyph_tex: texture_2d<f32>;
@group(0) @binding(1) var glyph_samp: sampler;

@vertex
fn vs_text(model: TextVertexInput) -> TextVertexOutput {
    var out: TextVertexOutput;
    out.clip_position = vec4<f32>(model.position, 0.0, 1.0);
    out.uv = model.uv;
    out.tint = model.tint;
    return out;
}

@fragment
fn fs_text(in: TextVertexOutput) -> @location(0) vec4<f32> {
    let coverage = textureSample(glyph_tex, glyph_samp, in.uv).r * in.tint.a;
    // Encode sRGB yang sama dengan fs_main agar warna teks konsisten.
    return vec4(pow(in.tint.rgb, vec3(2.2)), coverage);
}
