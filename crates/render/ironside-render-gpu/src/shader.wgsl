//! GPU Shader for Ferrum
//! Simple vertex/fragment shader for rendering rectangles.

const SHADER: &str = r#"
@vertex
fn vertex(@builtin(vertex_index) vertex_index : u32) -> @builtin(position) vec4<f32> {
    let positions = array<vec2<f32>, 4>( vec2<f32>(-1.0, -1.0), vec2<f32>( 1.0, -1.0), vec2<f32>(-1.0,  1.0), vec2<f32>( 1.0,  1.0) );
    return vec4<f32>(positions[vertex_index], 0.0, 1.0);
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.0, 0.0, 1.0); // Red
}
"#;

pub fn get_shader_code() -> &'static str {
    SHADER
}
