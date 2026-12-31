struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
    @location(1) point: vec3f,
    @location(2) normal: vec3f,
    @location(3) distance: f32,
    @location(4) uv: vec2f,
    @location(5) @interpolate(flat) layer: i32,
}
struct View {
    orbit: vec4f,
    eye: vec4f,
    rotation: vec4f,
    selection: vec4f,
    sky: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;

@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var tile_sampler: sampler;

@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f, @location(2) span: vec2f) -> Vertex {
    let face = u32(block.w) & 7u;
    let group_id = i32(block.w) / 8;
    let layer = (group_id - 1) * 3 + select(0, i32(face) - 1, face / 2u == 1u);
    let corner = array(0u,1u,3u,0u,3u,2u)[id];
    let uv = span * vec2f(f32(corner & 1u),f32(corner >> 1u));
    let side = 1.-f32(face & 1u);
    let axis = face/2u;
    let n = array(vec3f(1,0,0),vec3f(0,1,0),vec3f(0,0,1))[axis]*(side*2.-1.);
    let offset = array(vec3f(side,uv),vec3f(uv.x,side,uv.y),vec3f(uv,side))[axis];
    let d = (block.xyz - view.eye.xyz) + offset;
    let r = view.rotation;
    let forward = dot(d.xz, r.xy);
    let right = dot(d.xz, vec2f(-r.y, r.x));
    let up = d.y*r.z - forward*r.w;
    let depth = forward*r.z + d.y*r.w;
    let light = array(0.80,0.74,1.,0.49,0.86,0.66)[face];
    return Vertex(vec4f(vec2f(right*view.orbit.z/view.orbit.w, up)*1.428148, 0.04, depth),
        tint*light, d, n, depth,
        array(vec2f(uv.y*n.x,-uv.x),uv,vec2f(-uv.x*n.z,-uv.y))[axis],layer);
}

@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let gx = dpdx(in.uv);
    let gy = dpdy(in.uv);
    let point = in.point + view.eye.xyz - 0.002*in.normal;
    let cell = floor(point);
    let local = abs(fract(point)-0.5)*(vec3f(1)-abs(in.normal));
    let edge = max(max(local.x,local.y),local.z);
    if view.selection.w > 0 && all(cell==view.selection.xyz) && edge>0.478 {
        return vec4f(1.,0.96,0.75,1.);
    }
    let p = fract(cell*vec3f(0.1031,0.1030,0.0973));
    let hash = fract(dot(p,p.yzx+33.33));
    let variation = (hash-0.5)*0.12 - 0.085*smoothstep(0.478,0.5,edge);
    var base = in.color;
    if in.layer >= 0 {
        let texel = textureSampleGrad(tiles, tile_sampler, in.uv, in.layer, gx, gy);
        base *= mix(vec3f(0.15,0.25,0.12),texel.rgb,texel.a);
    }
    let color = base*(1.+variation*(1.-smoothstep(8.,30.,in.distance)));
    let ambient = mix(vec3f(0.15,0.21,0.36),vec3f(1.),view.sky.x);
    let lit = color * mix(ambient, vec3f(1.), clamp((in.color.r-0.86)*2.,0.,1.));
    return vec4f(mix(lit,vec3f(0.88,0.79,0.71)*ambient,smoothstep(16.,300.,in.distance)*0.38 + smoothstep(300.,65536.,in.distance)*0.44),1.);
}
