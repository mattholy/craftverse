// Camera layout and reversed depth projection match play.wgsl.
struct View {
    orbit: vec4f,
    eye: vec4f,
    rotation: vec4f,
    selection: vec4f,
    sky: vec4f,
}
struct Rig {
    feet_scale: vec4f,
    heading: vec4f,
    motion: vec4f,
}
struct Surface {
    @builtin(position) position: vec4f,
    @location(0) uv: vec4f,
    @location(1) light: f32,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> rig: Rig;
@group(0) @binding(2) var skin: texture_2d<f32>;

fn turn(p: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(c*p.x-s*p.y,s*p.x+c*p.y);
}

// Skin coordinates point up (+y), towards the character's left (+x)
// and forward (+z). Rotate limbs around the shoulders and hips.
fn animate(offset: vec3f, center: vec2f, part: u32) -> vec3f {
    var p = offset;
    let action = rig.motion.y;
    let t = rig.motion.z;
    let raise = smoothstep(0.,0.2,t) * (1. - smoothstep(0.8,1.,t));
    let wave = sin(t * 18.85) * raise;
    let crawl = rig.motion.w > 0.;
    if part == 0u {
        let head = clamp(-rig.heading.z,-0.8,0.8) + select(0.,0.32*wave,action==1.);
        p = vec3f(p.x, turn(p.yz,head));
        if action == 3. {
            let xz = turn(p.xz,0.6*wave);
            p = vec3f(xz.x,p.y,xz.y);
        }
    } else if part >= 2u {
        let arm = part < 4u;
        let sign = select(1.,-1.,part==3u || part==4u);
        let h = select(6.,5.,arm);
        p.y -= h;
        p = vec3f(p.x,turn(p.yz,sign*rig.motion.x));
        if arm && !crawl {
            if action == 2. || (action==0. && part==2u) {
                p = vec3f(turn(p.xy,-sign*(2.47*raise+0.32*wave)),p.z);
            }
        }
        p.y += h;
    }
    p += vec3f(center,0.);
    if crawl {
        // Lie flat with the face still pointing forwards.
        let length = center.y-16.;
        if part == 0u { return vec3f(p.x,4.+p.y-center.y,length+p.z); }
        return vec3f(p.x,4.-p.z,p.y-16.);
    }
    let bend = 1. - rig.heading.w;
    if bend > 0. && part == 1u {
        p = vec3f(p.x,turn(p.yz-vec2f(12.,0.),bend*2.1)+vec2f(12.,0.));
    } else if part == 0u || part == 2u || part == 3u {
        p.z += 19.*bend;
    }
    p.y *= rig.heading.w;
    return p;
}

@vertex fn vertex(@builtin(vertex_index) vertex_id: u32,
                  @location(0) origin: vec4f, @location(1) size: vec4f, @location(2) atlas: vec4f) -> Surface {
    let corner = array(0u,1u,3u,0u,3u,2u)[vertex_id];
    let texel = vec2f(f32(corner & 1u), f32(corner >> 1u));
    let side = u32(origin.w);
    let x = (texel.x-.5)*size.x;
    let y = (.5-texel.y)*size.y;
    let z = size.z*.5;
    let face = array(vec3f(x,y,z),vec3f(-z,y,x),vec3f(z,y,-x),
                     vec3f(-x,y,-z),vec3f(x,z,-y),vec3f(x,-z,y))[side];
    let p = animate(face,origin.xy,u32(origin.z))*rig.feet_scale.w;
    let heading = rig.heading.xy;
    let xz = p.x*vec2f(heading.x,-heading.y)+p.z*heading.yx;
    let d = rig.feet_scale.xyz - view.eye.xyz + vec3f(xz.x,p.y,xz.y);
    let r = view.rotation;
    let ahead = dot(d.xz,r.xy);
    let right = dot(d.xz,vec2f(-r.y,r.x));
    let up = d.y*r.z - ahead*r.w;
    let depth = ahead*r.z+d.y*r.w;
    let light = array(1.,.79,.86,.93,1.05,.60)[side];
    let uv = mix(vec2f(.001), size.xy-vec2f(.001), texel);
    return Surface(vec4f(vec2f(right*view.orbit.z/view.orbit.w,up)*1.428148,.04,depth),atlas+uv.xyxy,light);
}

@fragment fn fragment(in: Surface) -> @location(0) vec4f {
    let base = textureLoad(skin,vec2i(in.uv.xy),0);
    let coat = textureLoad(skin,vec2i(in.uv.zw),0);
    let ambient = mix(vec3f(.35,.41,.52),vec3f(1.),view.sky.x);
    return vec4f(mix(base.rgb,coat.rgb,coat.a)*in.light*ambient,1.);
}
