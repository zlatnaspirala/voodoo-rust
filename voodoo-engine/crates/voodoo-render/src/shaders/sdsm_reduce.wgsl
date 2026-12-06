@group(0) @binding(0) var depth_tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> depth_bounds: array<atomic<u32>, 2>;

var<workgroup> wg_min: atomic<u32>;
var<workgroup> wg_max: atomic<u32>;

@compute @workgroup_size(8, 8, 1)
fn cs_sdsm_bounds(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) lidx: u32,
) {
    if (lidx == 0u) {
        atomicStore(&wg_min, 0x3f800000u);
        atomicStore(&wg_max, 0u);
    }
    workgroupBarrier();

    let dims = textureDimensions(depth_tex, 0);
    if (gid.x < dims.x && gid.y < dims.y) {
        let d = textureLoad(depth_tex, gid.xy, 0).x;
        if (d < 0.9999 && d > 0.0001) {
            let bits = bitcast<u32>(d);
            atomicMin(&wg_min, bits);
            atomicMax(&wg_max, bits);
        }
    }
    workgroupBarrier();

    if (lidx == 0u) {
        atomicMin(&depth_bounds[0], atomicLoad(&wg_min));
        atomicMax(&depth_bounds[1], atomicLoad(&wg_max));
    }
}
