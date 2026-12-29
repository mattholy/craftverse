@vertex fn vertex(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f {
    let points = array(vec2f(0, 0.75), vec2f(-0.4, -0.6), vec2f(0.4, -0.6));
    return vec4f(points[id], 0, 1);
}

@fragment fn fragment() -> @location(0) vec4f {
    return vec4f(1, 0.8, 0.4, 1);
}
