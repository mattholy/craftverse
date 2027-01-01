struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
    @location(1) point: vec3f,
    @location(2) normal: vec3f,
    @location(3) @interpolate(flat) horizon: u32,
    @location(4) uv: vec2f,
    @location(5) @interpolate(flat) layer: i32,
    @location(6) @interpolate(flat) cutoff: f32,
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
@group(1) @binding(2) var<storage, read> face_layers: array<i32>;
@group(2) @binding(0) var atlas: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) index: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f, @location(2) span: vec2f) -> Vertex {
    let id = index % 18u;
    var face = u32(max(0.,block.w)) & 7u;
    var group_id = i32(block.w) / 8;
    var origin = block.xyz;
    var extent = span;
    var color = tint;
    let model = u32(max(block.w,0.)) >> 14u;
    if model > 0u {
        group_id &= 2047;
        if model==17u {
            if id>=12u {return Vertex(vec4f(0.,0.,0.,1.),vec3f(),vec3f(),vec3f(),0u,vec2f(),-1,0.);}
            face=5u;
        } else {
            let size=vec3f(span,select(f32(model)/16.,span.x,model==18u));
            let axis=id/6u;
            let positive=view.eye.xyz[axis]>=origin[axis]+size[axis]*0.5;
            face=axis*2u+select(1u,0u,positive);
            if positive {origin[axis]+=size[axis]-1.;}
            extent=array(size.yz,size.xz,size.xy)[axis];
        }
    } else if block.w < 0. {
        let code = u32(-1.-block.w);
        group_id = i32(code & 2047u);
        let depthCode = code >> 11u;
        let size = vec3f(span, select(f32(depthCode+1u), (f32(depthCode)-4095.)*16.,depthCode>=4096u));
        let axis = id/6u;
        origin.y -= size.y-1.;
        let positive = view.eye.xyz[axis] >= origin[axis]+size[axis]*0.5;
        face = axis*2u + select(1u,0u,positive);
        if positive { origin[axis] += size[axis]-1.; }
        extent = array(size.yz,size.xz,size.xy)[axis];
    } else if id >= 6u {
        // Exact meshes may share a batch with boxes after an edit.
        return Vertex(vec4f(0.,0.,0.,1.),vec3f(),vec3f(),vec3f(),0u,vec2f(),-1,0.);
    }
    var layer = face_layers[u32(group_id) * 6u + face];
    let corner = array(0u,1u,3u,0u,3u,2u)[id%6u];
    var uv = extent * vec2f(f32(corner & 1u),f32(corner >> 1u));
    let side = 1.-f32(face & 1u);
    let axis = face/2u;
    let n = array(vec3f(1,0,0),vec3f(0,1,0),vec3f(0,0,1))[axis]*(side*2.-1.);
    var offset = array(vec3f(side,uv),vec3f(uv.x,side,uv.y),vec3f(uv,side))[axis];
    if model==17u {
        offset.z=select(uv.x,1.-uv.x,id>=6u);
    } else if model==18u {
        uv /= extent;
    } else if model>0u && layer>=8192 {
        // Wall variants keep a continuous vertical sprite across offset boxes.
        let y = fract(block.y) - f32(layer >> 14u)/16.;
        let center = vec2f(0.5)-extent*0.5;
        uv += array(vec2f(y,center.y),center,vec2f(center.x,y))[axis];
        layer &= 4095;
    } else if model>0u {
        uv+=fract(array(origin.yz,origin.xz,origin.xy)[axis]);
    }
    var d = (origin - view.eye.xyz) + offset;
    let r = view.rotation;
    let forward = dot(d.xz, r.xy);
    let right = dot(d.xz, vec2f(-r.y, r.x));
    let up = d.y*r.z - forward*r.w;
    let depth = forward*r.z + d.y*r.w;
    // Thin cutout vegetation continuously before the coarsest terrain tier.
    // Use the root position for both planes so the plant stays together.
    var cutoff=0.10;
    if model==17u {
        let meters=length(block.xyz-view.eye.xyz);
        cutoff+=0.91*smoothstep(65.,225.,meters);
    }
    let light = array(0.80,0.74,1.,0.49,0.86,0.66)[face];
    var tile_uv = array(vec2f(uv.y*n.x,-uv.x),uv,vec2f(-uv.x*n.z,-uv.y))[axis];
    // Bit 12 rotates a side texture by a quarter turn for horizontal pillars.
    if layer >= 4096 {
        tile_uv = vec2f(-tile_uv.y, tile_uv.x);
        layer &= 4095;
    }
    return Vertex(vec4f(vec2f(right*view.orbit.z/view.orbit.w, up)*1.428148, 0.04, depth),
        color*light, d, n, index / 18u,
        tile_uv, layer, cutoff);
}

@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let gx = dpdx(in.uv);
    let gy = dpdy(in.uv);
    let point = in.point + view.eye.xyz - 0.002*in.normal;
    let cell = floor(point);
    let local = abs(fract(point)-0.5)*(vec3f(1)-abs(in.normal));
    let edge = max(max(local.x,local.y),local.z);
    // A moving camera may still be seeing the previous horizon. Its
    // samples must not overwrite a complete, newer close-up footprint.
    if in.horizon != 0u && view.orbit.y > 0. {
        let delta = abs(floor(cell.xz / 16.) - floor(view.eye.xz / 16.));
        if max(delta.x,delta.y) <= view.orbit.y { discard; }
    }
    if view.selection.w > 0 && all(cell==view.selection.xyz) && edge>0.478 {
        return vec4f(1.,0.96,0.75,1.);
    }
    var base = in.color;
    if in.layer >= 0 {
        // Wrap within the tile, retaining the continuous derivatives at voxel seams.
        let cellUV = vec2f(f32(in.layer & 3), f32((in.layer >> 2u) & 3));
        let texel = textureSampleGrad(tiles, tile_sampler, (cellUV+fract(in.uv))*.25, in.layer >> 4u, gx*.25, gy*.25);
        if texel.a<in.cutoff {discard;}
        base *= texel.rgb;
    }
    let range = length(in.point);
    let ambient = mix(vec3f(0.15,0.21,0.36),vec3f(1.),view.sky.x);
    let lit = base * mix(ambient, vec3f(1.), clamp((base.r-0.86)*2.,0.,1.));
    // Keep clear-weather ridge contrast through the longest preset.
    // Rain still scatters light more strongly and shortens visibility.
    let clear = smoothstep(100.,1050.,range)*.07 + smoothstep(450.,6500.,range)*.14
        + smoothstep(6500.,34000.,range)*.16 + smoothstep(34000.,66000.,range)*.38;
    let haze = mix(clear, smoothstep(120.,7000.,range)*.86, view.sky.y);
    let air = mix(vec3f(0.12,0.15,0.23),mix(vec3f(0.77,0.87,0.99),vec3f(.43,.51,.58),view.sky.y*.75),view.sky.x);
    var color=mix(lit,air,haze);
    // Only blend when the view segment actually crosses the cloud plane.
    let delta=view.eye.w;
    if delta*in.point.y>0. && abs(delta)<abs(in.point.y) && textureDimensions(atlas).y==2336u {
        let fraction=delta/in.point.y;
        let angle=view.sky.z*6.2831853;
        let drift=vec2f(cos(angle)-1.,sin(angle))*420.;
        let uvCloud=vec2i(floor((in.point.xz*fraction+view.eye.xz+drift)/48.)) & vec2i(255);
        let sample=textureLoad(atlas,vec2i(uvCloud.x%32,288+uvCloud.y*8+uvCloud.x/32),0);
        let cloud=mix(vec3f(.085,.106,.18),vec3f(.98,.99,1.),view.sky.x);
        color=mix(color,cloud,sample.a*sample.r*.82*(1.-smoothstep(9000.,24000.,range*fraction)));
    }
    if in.horizon != 0u && view.orbit.x > 0. {
        let horizontal = length(in.point.xz);
        if horizontal > view.orbit.x {
            let fade = smoothstep(view.orbit.x,view.orbit.x * 1.125,horizontal);
            let sky = sky_color(normalize(in.point),view.sky,vec4f(0.,view.eye.xz,view.eye.w));
            color = mix(color,sky.rgb,fade);
        }
    }
    return vec4f(color,1.);
}
