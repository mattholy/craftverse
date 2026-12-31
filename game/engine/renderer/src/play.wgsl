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
    var face = u32(max(0.,block.w)) & 7u;
    var group_id = i32(block.w) / 8;
    var origin = block.xyz;
    var extent = span;
    var color = tint;
    let slope = block.w <= -8388608.;
    let heights = vec4f(block.y,tint);
    if slope {
        let code = u32(-block.w-8388608.);
        group_id = i32(code & 127u);
        let rgb = u32(span.y);
        color = select(vec3f(f32(rgb>>16u),f32((rgb>>8u)&255u),f32(rgb&255u))/255.,vec3f(1.),group_id>0);
        let axis = id/6u;
        let skirt = clamp(span.x*2.,64.,4096.);
        extent = array(vec2f(skirt,span.x),vec2f(span.x),vec2f(span.x,skirt))[axis];
        let positive = axis==1u || view.eye.xyz[axis] >= origin[axis]+span.x*0.5;
        face = axis*2u + select(1u,0u,positive);
        if axis!=1u {
            origin.y -= skirt-1.;
            if positive { origin[axis] += span.x-1.; }
        }
    } else if block.w < 0. {
        let code = u32(-1.-block.w);
        group_id = i32(code & 127u);
        let size = vec3f(span, f32((code >> 7u)+1u));
        let axis = id/6u;
        origin.y -= size.y-1.;
        let positive = view.eye.xyz[axis] >= origin[axis]+size[axis]*0.5;
        face = axis*2u + select(1u,0u,positive);
        if positive { origin[axis] += size[axis]-1.; }
        extent = array(size.yz,size.xz,size.xy)[axis];
    } else if id >= 6u {
        // Exact meshes may share a batch with boxes after an edit.
        return Vertex(vec4f(0.,0.,0.,1.),vec3f(),vec3f(),vec3f(),0.,vec2f(),-1);
    }
    var layer = (group_id - 1) * 3 + select(0, i32(face) - 1, face / 2u == 1u);
    // Split the top along the gentler diagonal, keeping each skirt intact.
    let flip = slope && face==2u && abs(heights.x-heights.w)>abs(heights.y-heights.z);
    let corner = array(0u,1u,3u,0u,3u,2u)[id%6u] ^ u32(flip);
    let uv = extent * vec2f(f32(corner & 1u),f32(corner >> 1u));
    let side = 1.-f32(face & 1u);
    let axis = face/2u;
    let n = array(vec3f(1,0,0),vec3f(0,1,0),vec3f(0,0,1))[axis]*(side*2.-1.);
    let offset = array(vec3f(side,uv),vec3f(uv.x,side,uv.y),vec3f(uv,side))[axis];
    var d = (origin - view.eye.xyz) + offset;
    if slope {
        let at = (origin.xz - block.xz + offset.xz) / span.x;
        // The last mip is the actual material average, including resource
        // overrides. Interpolate it on the same triangles as the relief.
        let code = u32(-block.w-8388608.);
        if code>=128u {
            let layers = array(code & 127u,(code>>7u)&127u,code>>14u,u32(span.y));
            let index = i32(layers[u32(at.x)+2u*u32(at.y)]);
            let texel=textureSampleLevel(tiles,tile_sampler,vec2f(0.5),(index-1)*3+1,4.);
            color=mix(vec3f(0.15,0.25,0.12),texel.rgb,texel.a);
            layer=-1;
        }
        d.y += dot(heights,vec4f((1.-at.x)*(1.-at.y),at.x*(1.-at.y),(1.-at.x)*at.y,at.x*at.y))-block.y;
        let grade = vec2f(heights.y+heights.w-heights.x-heights.z,
                          heights.z+heights.w-heights.x-heights.y)/(2.*span.x);
        color *= clamp(1.+dot(grade,vec2f(0.24,-0.32)),0.74,1.12);
    }
    let r = view.rotation;
    let forward = dot(d.xz, r.xy);
    let right = dot(d.xz, vec2f(-r.y, r.x));
    let up = d.y*r.z - forward*r.w;
    let depth = forward*r.z + d.y*r.w;
    let light = array(0.80,0.74,1.,0.49,0.86,0.66)[face];
    return Vertex(vec4f(vec2f(right*view.orbit.z/view.orbit.w, up)*1.428148, 0.04, depth),
        color*light, d, n, depth,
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
    // Keep block-scale variation as textures converge to their last mip.
    let range = length(in.point);
    let clump = floor(point.xz/4.);
    let q = fract(clump.xyx*vec3f(.1031,.11369,.13787));
    let fleck = fract(dot(q,q.yzx+31.32));
    let grain = (hash-0.5)*0.085*(1.-smoothstep(180.,680.,range))
              + (fleck-0.5)*0.09*(1.-smoothstep(380.,1400.,range));
    let color = base*(1.+mix(variation,grain,smoothstep(8.,30.,range)));
    let ambient = mix(vec3f(0.15,0.21,0.36),vec3f(1.),view.sky.x);
    let lit = color * mix(ambient, vec3f(1.), clamp((base.r-0.86)*2.,0.,1.));
    let haze = smoothstep(28.,460.,range)*0.31 + smoothstep(180.,1850.,range)*0.34 + smoothstep(1850.,38000.,range)*0.17;
    let air = mix(vec3f(0.12,0.15,0.23),mix(vec3f(0.77,0.87,0.99),vec3f(.43,.51,.58),view.sky.y*.75),view.sky.x);
    return vec4f(mix(lit,air,haze),1.);
}
