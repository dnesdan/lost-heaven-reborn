struct Camera { view_projection: mat4x4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
// Host inspection only. The default and all overlays retain source behavior.
struct LabEnvironment {
 model: mat4x4<f32>,
 eye_time: vec4<f32>,
 sun_direction_ambient: vec4<f32>,
 sun_color_intensity: vec4<f32>,
 controls: vec4<f32>,
 fog_color_start: vec4<f32>,
 fog: vec4<f32>,
 viewport_wind: vec4<f32>,
 planar_reflection: vec4<f32>,
 layered_fog_color_density: vec4<f32>,
 layered_fog_heights_enabled: vec4<f32>,
 sun_view_proj: mat4x4<f32>,
 shadow_params: vec4<f32>,
 water_uv_scroll: vec4<f32>,
 planar_plane: vec4<f32>,
 fog_mode_density: vec4<f32>,
};
@group(0) @binding(1) var<uniform> lab: LabEnvironment;
struct DynamicLight {
 pos_radius: vec4<f32>,
 color_intensity: vec4<f32>,
 dir_outer: vec4<f32>,
 inner_pad: vec4<f32>,
};
struct DynamicLightsBuffer {
 count: vec4<u32>,
 lights: array<DynamicLight>,
};
@group(0) @binding(2) var<storage, read> dynamic_lights: DynamicLightsBuffer;
@group(0) @binding(3) var planar_reflection_texture: texture_2d<f32>;
@group(0) @binding(4) var planar_reflection_sampler: sampler;
@group(0) @binding(5) var sun_shadow_texture: texture_depth_2d;
@group(0) @binding(6) var sun_shadow_sampler: sampler_comparison;
struct GpuDrawInstance {
 model: mat4x4<f32>,
 normal_mat: mat4x4<f32>,
 mat_color: vec4<f32>,
 mat_cutoff: vec4<f32>,
 mat_reflection: vec4<f32>,
 mat_env_params: vec4<f32>,
 mat_flags: vec4<f32>,
 skin_params: vec4<u32>,
};
@group(0) @binding(7) var<storage, read> draw_instances: array<GpuDrawInstance>;
struct GpuBoneMatrixPair {
 pos_mat: mat4x4<f32>,
 norm_mat: mat4x4<f32>,
};
@group(0) @binding(8) var<storage, read> bone_matrices: array<GpuBoneMatrixPair>;
struct GpuProjector {
 inv_world: mat4x4<f32>,
 dir_reverse: vec4<f32>,
 color_alpha: vec4<f32>,
 params: vec4<f32>,
};
struct ProjectorsUniform {
 count: vec4<u32>,
 projectors: array<GpuProjector, 8>,
};
@group(0) @binding(9) var<uniform> projectors: ProjectorsUniform;
@group(0) @binding(10) var projector_textures: texture_2d_array<f32>;
@group(0) @binding(11) var projector_sampler: sampler;
@group(1) @binding(0) var color_texture: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
struct Output {
 @builtin(position) position: vec4<f32>,
 @location(0) uv: vec2<f32>,
 @location(1) uv2: vec2<f32>,
 @location(2) diffuse: vec4<f32>,
 @location(3) world: vec3<f32>,
 @location(4) normal: vec3<f32>,
 @location(5) @interpolate(flat) draw_id: u32,
};
struct SkinnedVertex {
 position: vec3<f32>,
 normal: vec3<f32>,
};
fn skin_pos_nrm(
 position: vec3<f32>,
 normal: vec3<f32>,
 joints: vec2<u32>,
 weight: f32,
 bone_offset: u32,
 bone_count: u32,
) -> SkinnedVertex {
 if bone_count == 0u {
   return SkinnedVertex(position, normal);
 }
 let total_bones = arrayLength(&bone_matrices);
 if total_bones == 0u || bone_offset >= total_bones {
   return SkinnedVertex(position, normal);
 }
 let avail = min(bone_count, total_bones - bone_offset);
 let j0 = bone_offset + min(joints.x, avail - 1u);
 let b0 = bone_matrices[j0];
 let p0 = (b0.pos_mat * vec4<f32>(position, 1.0)).xyz;
 let has_nrm = dot(normal, normal) > 0.25;
 let n0 = select(vec3<f32>(0.0), (b0.norm_mat * vec4<f32>(normal, 0.0)).xyz, has_nrm);
 if joints.x == joints.y || weight == 1.0 {
   return SkinnedVertex(p0, n0);
 }
 let j1 = bone_offset + min(joints.y, avail - 1u);
 let b1 = bone_matrices[j1];
 let p1 = (b1.pos_mat * vec4<f32>(position, 1.0)).xyz;
 let n1 = select(vec3<f32>(0.0), (b1.norm_mat * vec4<f32>(normal, 0.0)).xyz, has_nrm);
 let w1 = 1.0 - weight;
 return SkinnedVertex(p0 * weight + p1 * w1, n0 * weight + n1 * w1);
}
fn basic_vertex(position: vec3<f32>, uv: vec2<f32>, draw_id: u32) -> Output {
 var result: Output;
 result.position = camera.view_projection * vec4<f32>(position, 1.0);
 result.world = position;
 result.uv = uv;
 result.uv2 = vec2<f32>(0.0);
 result.diffuse = vec4<f32>(0.0);
 result.normal = vec3<f32>(0.0);
 result.draw_id = draw_id;
 return result;
}
@vertex fn vs_shadow(
 @location(0) position: vec3<f32>,
 @builtin(instance_index) instance_index: u32,
) -> @builtin(position) vec4<f32> {
 let inst = draw_instances[instance_index];
 let world = inst.model * vec4<f32>(position, 1.0);
 return camera.view_projection * world;
}
@vertex fn vs_shadow_skinned(
 @location(0) position: vec3<f32>,
 @location(5) joints: vec2<u32>,
 @location(6) weight: f32,
 @builtin(instance_index) instance_index: u32,
) -> @builtin(position) vec4<f32> {
 let inst = draw_instances[instance_index];
 let skinned = skin_pos_nrm(position, vec3<f32>(0.0), joints, weight, inst.skin_params.x, inst.skin_params.y);
 let world = inst.model * vec4<f32>(skinned.position, 1.0);
 return camera.view_projection * world;
}
struct ShadowCutoutOutput {
 @builtin(position) position: vec4<f32>,
 @location(0) uv: vec2<f32>,
 @location(1) @interpolate(flat) draw_id: u32,
};
@vertex fn vs_shadow_cutout(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @builtin(instance_index) instance_index: u32,
) -> ShadowCutoutOutput {
 let inst = draw_instances[instance_index];
 var result: ShadowCutoutOutput;
 let world = inst.model * vec4<f32>(position, 1.0);
 result.position = camera.view_projection * world;
 result.uv = uv;
 result.draw_id = instance_index;
 return result;
}
@vertex fn vs_shadow_cutout_skinned(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @location(5) joints: vec2<u32>,
 @location(6) weight: f32,
 @builtin(instance_index) instance_index: u32,
) -> ShadowCutoutOutput {
 let inst = draw_instances[instance_index];
 let skinned = skin_pos_nrm(position, vec3<f32>(0.0), joints, weight, inst.skin_params.x, inst.skin_params.y);
 var result: ShadowCutoutOutput;
 let world = inst.model * vec4<f32>(skinned.position, 1.0);
 result.position = camera.view_projection * world;
 result.uv = uv;
 result.draw_id = instance_index;
 return result;
}
@vertex fn vertex(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @builtin(instance_index) instance_index: u32,
) -> Output {
 let inst = draw_instances[instance_index];
 let world = (inst.model * vec4<f32>(position, 1.0)).xyz;
 return basic_vertex(world, uv, instance_index);
}
@vertex fn vertex_lab(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @builtin(instance_index) instance_index: u32,
) -> Output {
 let inst = draw_instances[instance_index];
 let world = lab.model * (inst.model * vec4<f32>(position, 1.0));
 var result = basic_vertex(world.xyz, uv, instance_index);
 result.position = camera.view_projection * world;
 return result;
}
@vertex fn vertex_original(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @location(2) uv2: vec2<f32>,
 @location(3) diffuse: vec4<f32>,
 @location(4) normal: vec3<f32>,
 @builtin(instance_index) instance_index: u32,
) -> Output {
 let inst = draw_instances[instance_index];
 var result: Output;
 let world = lab.model * (inst.model * vec4<f32>(position, 1.0));
 result.world = world.xyz;
 result.position = camera.view_projection * world;
 result.uv = uv; result.uv2 = uv2; result.diffuse = diffuse;
 result.draw_id = instance_index;
 if dot(normal, normal) > 0.25 {
   let inst_nrm = (inst.normal_mat * vec4<f32>(normal, 0.0)).xyz;
   let transformed = (lab.model * vec4<f32>(inst_nrm, 0.0)).xyz;
   let len2 = dot(transformed, transformed);
   result.normal = select(vec3<f32>(0.0), transformed * inverseSqrt(max(len2, 1e-12)), len2 > 1e-8);
 } else {
   result.normal = vec3<f32>(0.0);
 }
 return result;
}
@vertex fn vertex_original_skinned(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @location(2) uv2: vec2<f32>,
 @location(3) diffuse: vec4<f32>,
 @location(4) normal: vec3<f32>,
 @location(5) joints: vec2<u32>,
 @location(6) weight: f32,
 @builtin(instance_index) instance_index: u32,
) -> Output {
 let inst = draw_instances[instance_index];
 let has_rest_normal = dot(normal, normal) > 0.25;
 let skinned = skin_pos_nrm(position, normal, joints, weight, inst.skin_params.x, inst.skin_params.y);
 var result: Output;
 let world = lab.model * (inst.model * vec4<f32>(skinned.position, 1.0));
 result.world = world.xyz;
 result.position = camera.view_projection * world;
 result.uv = uv; result.uv2 = uv2; result.diffuse = diffuse;
 result.draw_id = instance_index;
 if has_rest_normal {
   let inst_nrm = (inst.normal_mat * vec4<f32>(skinned.normal, 0.0)).xyz;
   let transformed = (lab.model * vec4<f32>(inst_nrm, 0.0)).xyz;
   let len2 = dot(transformed, transformed);
   result.normal = select(vec3<f32>(0.0), transformed * inverseSqrt(max(len2, 1e-12)), len2 > 1e-8);
 } else {
   result.normal = vec3<f32>(0.0);
 }
 return result;
}
@fragment fn fragment(input: Output) -> @location(0) vec4<f32> {
 if lab.planar_reflection.w > 0.5 && (dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 0.0 { discard; }
 return textureSample(color_texture, color_sampler, input.uv);
}

// Derivative face normals are a host preview. They are oriented towards the
// inspection eye for two-sided meshes; source smooth normals remain unchanged.
fn lab_normal(input: Output) -> vec3<f32> {
 let face = cross(dpdx(input.world), dpdy(input.world));
 var normal = face / max(length(face), 0.000001);
 if dot(normal, lab.eye_time.xyz - input.world) < 0.0 { normal = -normal; }
 return normal;
}
// Use interpolated GPU smooth vertex normals when present; otherwise fall back
// to derivative face normals in uniform control flow for bit-identical defaults.
fn surface_normal(input: Output) -> vec3<f32> {
 let fallback = lab_normal(input);
 let len2 = dot(input.normal, input.normal);
 if len2 > 1e-4 {
   return input.normal / sqrt(max(len2, 1e-12));
 }
 return fallback;
}
fn compute_fog_factor(distance: f32) -> f32 {
 let mode = lab.fog_mode_density.x;
 if mode < 0.5 {
   return clamp((distance - lab.fog_color_start.w) / max(lab.fog.x - lab.fog_color_start.w, 1e-5), 0.0, 1.0);
 }
 let d = max(distance, 0.0) * max(lab.fog_mode_density.y, 0.0);
 if mode < 1.5 {
   return clamp(1.0 - exp(-d), 0.0, 1.0);
 }
 return clamp(1.0 - exp(-(d * d)), 0.0, 1.0);
}
fn lab_color(input: Output, source: vec4<f32>, normal: vec3<f32>, no_fog: bool) -> vec4<f32> {
 if lab.controls.x == 0.0 { return source; }
 if lab.controls.w == 2.0 { return vec4<f32>(normal * 0.5 + vec3<f32>(0.5), source.a); }
 if lab.controls.w == 3.0 { return vec4<f32>(fract(input.uv), 0.25, source.a); }
 var rgb = source.rgb;
 if lab.controls.w == 1.0 {
   let direct = max(dot(normal, lab.sun_direction_ambient.xyz), 0.0);
   rgb *= vec3<f32>(lab.sun_direction_ambient.w) + lab.sun_color_intensity.rgb * (lab.sun_color_intensity.w * direct);
 }
 let luminance = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
 rgb = mix(vec3<f32>(luminance), rgb, lab.controls.z) * lab.controls.y;
 if !no_fog {
   if lab.fog.y != 0.0 {
     let distance = length(input.world - lab.eye_time.xyz);
     let amount = compute_fog_factor(distance);
     rgb = mix(rgb, lab.fog_color_start.rgb, amount);
   }
   if lab.layered_fog_heights_enabled.z != 0.0 {
     let bottom_y = lab.layered_fog_heights_enabled.x;
     let top_y = lab.layered_fog_heights_enabled.y;
     let density = lab.layered_fog_color_density.w;
     let span = max(top_y - bottom_y, 0.001);
     let height_t = clamp((top_y - input.world.y) / span, 0.0, 1.0);
     let dist = length(input.world - lab.eye_time.xyz);
     let layer_amount = clamp(1.0 - exp(-dist * density * height_t), 0.0, 1.0);
     rgb = mix(rgb, lab.layered_fog_color_density.rgb, layer_amount);
   }
 }
 return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), source.a);
}
fn apply_projectors(world: vec3<f32>, normal: vec3<f32>, base_rgb: vec3<f32>) -> vec3<f32> {
 let count = min(projectors.count.x, 8u);
 if count == 0u { return base_rgb; }
 if lab.controls.x != 0.0 && lab.controls.w >= 2.0 { return base_rgb; }
 var rgb = base_rgb;
 for (var i = 0u; i < count; i += 1u) {
   let proj = projectors.projectors[i];
   let is_ortho = proj.params.y > 0.5;
   let local = (proj.inv_world * vec4<f32>(world, 1.0)).xyz;
   let z = local.z;
   let min_z = select(0.0001, 0.0, is_ortho);
   if z <= min_z || z >= 1.0 { continue; }
   let scale = select(z, 1.0, is_ortho);
   let px = local.x / scale;
   let py = local.y / scale;
   if abs(px) > 1.0 || abs(py) > 1.0 { continue; }
   let dir = proj.dir_reverse.xyz;
   let reverse = proj.dir_reverse.w;
   let facing = dot(normal, -dir);
   if facing <= -reverse { continue; }
   let facing_fade = smoothstep(-reverse, -reverse + 0.15, facing);
   let edge = max(abs(px), abs(py));
   let edge_fade = 1.0 - smoothstep(0.85, 1.0, edge);
   let mode_u = u32(round(max(proj.params.x, 0.0)));
   let is_blend = (mode_u & 1u) != 0u;
   let fade_bits = mode_u & 12u;
   var z_fade = 1.0;
   if fade_bits == 4u {
     z_fade = clamp(1.0 - z, 0.0, 1.0);
   } else if fade_bits == 8u {
     z_fade = clamp(1.0 - abs(z * 2.0 - 1.0), 0.0, 1.0);
   }
   let uv = vec2<f32>(px * 0.5 + 0.5, 0.5 - py * 0.5);
   var proj_sample = vec4<f32>(1.0);
   let layer_f = proj.params.z;
   if layer_f >= -0.5 {
     let layer_u = min(u32(round(layer_f)), 7u);
     proj_sample = textureSampleLevel(projector_textures, projector_sampler, uv, layer_u, 0.0);
   } else {
     let shape = u32(round(max(proj.params.w, 0.0)));
     let p = vec2<f32>(px, py);
     if shape == 0u {
       // Dual-beam headlight projection.
       let left_d = length(vec2<f32>((px + 0.34) * 1.45, py * 1.35));
       let right_d = length(vec2<f32>((px - 0.34) * 1.45, py * 1.35));
       let left_beam = exp(-left_d * left_d * 2.2) * (1.0 - smoothstep(0.35, 1.0, left_d));
       let right_beam = exp(-right_d * right_d * 2.2) * (1.0 - smoothstep(0.35, 1.0, right_d));
       let center_r = length(vec2<f32>(px * 0.95, py * 1.15));
       let fill = (1.0 - smoothstep(0.15, 0.98, center_r)) * 0.45;
       let mask = clamp(max(left_beam, right_beam) * 0.95 + fill, 0.0, 1.0);
       proj_sample = vec4<f32>(vec3<f32>(1.0), mask);
     } else if shape == 1u {
       // Radial brake / spotlight glow.
       let r = length(p);
       let mask = exp(-r * r * 2.6) * (1.0 - smoothstep(0.25, 1.0, r));
       proj_sample = vec4<f32>(vec3<f32>(1.0), mask);
     } else {
       // Rounded-rect projected shadow.
       let d = length(max(abs(p) - vec2<f32>(0.55, 0.70), vec2<f32>(0.0)));
       let mask = 1.0 - smoothstep(0.05, 0.32, d);
       proj_sample = vec4<f32>(vec3<f32>(1.0), mask);
     }
   }
   let weight = proj.color_alpha.w * z_fade * edge_fade * facing_fade;
   let proj_rgb = proj_sample.rgb * proj.color_alpha.rgb;
   if is_blend {
     rgb = mix(rgb, proj_rgb, clamp(proj_sample.a * weight, 0.0, 1.0));
   } else {
     rgb += proj_rgb * (proj_sample.a * weight);
   }
 }
 return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}
fn apply_dynamic_lights(world: vec3<f32>, normal: vec3<f32>, base_rgb: vec3<f32>) -> vec3<f32> {
 let count = min(dynamic_lights.count.x, arrayLength(&dynamic_lights.lights));
 if count == 0u { return base_rgb; }
 var accum = vec3<f32>(0.0);
 for (var i = 0u; i < count; i += 1u) {
   let light = dynamic_lights.lights[i];
   let radius = light.pos_radius.w;
   if radius <= 0.0 { continue; }
   let to_light = light.pos_radius.xyz - world;
   let dist_sq = dot(to_light, to_light);
   if dist_sq >= radius * radius { continue; }
   let dist = sqrt(dist_sq);
   let t = clamp(1.0 - dist / radius, 0.0, 1.0);
   let atten = t * t;
   let ldir = to_light / max(dist, 0.0001);
   var spot = 1.0;
   if light.dir_outer.w > -1.0 {
     let sdir = light.dir_outer.xyz / max(length(light.dir_outer.xyz), 0.0001);
     let cos_theta = select(dot(-ldir, sdir), 1.0, dist < 0.0001);
     let outer = light.dir_outer.w;
     let inner = light.inner_pad.x;
     let st = clamp((cos_theta - outer) / max(inner - outer, 1e-6), 0.0, 1.0);
     spot = st * st * (3.0 - 2.0 * st);
   }
   let ndotl = 0.35 + 0.65 * max(dot(normal, ldir), 0.0);
   accum += (base_rgb * 0.85 + vec3<f32>(0.15)) * light.color_intensity.rgb * (light.color_intensity.w * atten * spot * ndotl);
 }
 return clamp(base_rgb + accum, vec3<f32>(0.0), vec3<f32>(1.0));
}
fn sample_sun_shadow(world_pos: vec3<f32>, strength_scale: f32) -> f32 {
 if lab.shadow_params.x < 0.5 { return 1.0; }
 let clip = lab.sun_view_proj * vec4<f32>(world_pos, 1.0);
 let ndc = clip.xyz / clip.w;
 let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
 if uv.x < 0.01 || uv.x > 0.99 || uv.y < 0.01 || uv.y > 0.99 || ndc.z <= 0.0 || ndc.z >= 1.0 {
   return 1.0;
 }
 let half_t = lab.shadow_params.w * 0.5;
 let depth = ndc.z - lab.shadow_params.z;
 let s0 = textureSampleCompareLevel(sun_shadow_texture, sun_shadow_sampler, uv + vec2<f32>(-half_t, -half_t), depth);
 let s1 = textureSampleCompareLevel(sun_shadow_texture, sun_shadow_sampler, uv + vec2<f32>( half_t, -half_t), depth);
 let s2 = textureSampleCompareLevel(sun_shadow_texture, sun_shadow_sampler, uv + vec2<f32>(-half_t,  half_t), depth);
 let s3 = textureSampleCompareLevel(sun_shadow_texture, sun_shadow_sampler, uv + vec2<f32>( half_t,  half_t), depth);
 let pcf = (s0 + s1 + s2 + s3) * 0.25;
 return mix(1.0 - lab.shadow_params.y * strength_scale, 1.0, pcf);
}
@fragment fn fragment_lab(input: Output) -> @location(0) vec4<f32> {
 if lab.planar_reflection.w > 0.5 && (dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 0.0 { discard; }
 let normal = lab_normal(input);
 var source = textureSample(color_texture, color_sampler, input.uv);
 if lab.shadow_params.x > 0.5 {
   source = vec4<f32>(source.rgb * sample_sun_shadow(input.world, 1.0), source.a);
 }
 let color = lab_color(input, source, normal, false);
 let lit = apply_dynamic_lights(input.world, normal, color.rgb);
 let projected = apply_projectors(input.world, normal, lit);
 return vec4<f32>(projected, color.a);
}
// Host inspection cutoff, not reconstructed original alpha-test behavior.
@fragment fn fragment_inspection_cutout(input: Output) -> @location(0) vec4<f32> {
 if lab.planar_reflection.w > 0.5 && (dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 0.0 { discard; }
 let normal = lab_normal(input);
 let color = textureSample(color_texture, color_sampler, input.uv);
 if color.a < 0.5 { discard; }
 let lit = lab_color(input, color, normal, false);
 return vec4<f32>(apply_dynamic_lights(input.world, normal, lit.rgb), lit.a);
}

struct MaterialParameters {
 color: vec4<f32>,
 cutoff: vec4<f32>,
 reflection: vec4<f32>,
 env_params: vec4<f32>,
 flags: vec4<f32>,
};
@group(2) @binding(0) var<uniform> material: MaterialParameters;
@group(2) @binding(1) var env_texture: texture_2d<f32>;
@group(2) @binding(2) var env_sampler: sampler;
@group(3) @binding(0) var lighting_texture: texture_2d<f32>;
@group(3) @binding(1) var lighting_sampler: sampler;
fn effective_material(draw_id: u32) -> MaterialParameters {
 let inst = draw_instances[draw_id];
 var mat: MaterialParameters;
 if (inst.skin_params.z & 1u) != 0u {
   mat = MaterialParameters(
     inst.mat_color,
     inst.mat_cutoff,
     inst.mat_reflection,
     inst.mat_env_params,
     inst.mat_flags,
   );
 } else {
   mat = material;
 }
 if (inst.skin_params.z & 2u) != 0u {
   mat.cutoff.y = 0.0;
 }
 return mat;
}
@fragment fn fs_shadow_cutout(input: ShadowCutoutOutput) {
 let mat = effective_material(input.draw_id);
 let alpha = textureSample(color_texture, color_sampler, input.uv).a * mat.color.a;
 if alpha < mat.cutoff.x { discard; }
}
// Original material decisions only; legacy inspection and menu shaders above
// keep their separately selected presentation policy.
fn original_color(input: Output, normal: vec3<f32>, mat: MaterialParameters) -> vec4<f32> {
 var uv = input.uv;
 if lab.water_uv_scroll.z > 0.5
   && mat.flags.y > 0.5
   && mat.reflection.w > 0.5
   && abs(normal.y) > 0.85
   && (lab.planar_reflection.x <= 0.5
       || (lab.planar_reflection.y > 0.5
           && abs(dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 1.5))
 {
   uv += lab.water_uv_scroll.xy;
 }
 let base = textureSample(color_texture, color_sampler, uv);
 var color = base * mat.color;
 if mat.cutoff.y == 1.0 {
   let illumination = clamp(textureSample(lighting_texture, lighting_sampler, input.uv2).rgb + input.diffuse.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
   var rgb = illumination;
   if mat.cutoff.w != 0.0 { rgb = illumination * base.rgb * mat.cutoff.z; }
   color = vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
 } else if mat.cutoff.y == 2.0 {
   color = vec4<f32>(clamp(base.rgb * input.diffuse.rgb * mat.cutoff.z, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
 }
 if color.a < mat.cutoff.x { discard; }
 return color;
}

fn apply_reflection(world: vec3<f32>, normal: vec3<f32>, base_rgb: vec3<f32>, base_alpha: f32, frag_pos: vec2<f32>, mat: MaterialParameters) -> vec3<f32> {
 let strength = mat.reflection.w;
 if strength <= 0.001 { return base_rgb; }
 if lab.controls.x != 0.0 && lab.controls.w >= 2.0 { return base_rgb; }
 let to_eye = lab.eye_time.xyz - world;
 let to_eye_len = length(to_eye);
 let v = select(vec3<f32>(0.0, 0.0, 1.0), to_eye / max(to_eye_len, 0.0001), to_eye_len > 0.0001);
 let r = reflect(-v, normal);
 var planar_weight = 0.0;
 var planar_rgb = vec3<f32>(0.0);
 var planar_is_water = false;
 if mat.flags.y > 0.5 && lab.planar_reflection.x > 0.5 {
   planar_is_water = lab.planar_reflection.y > 0.5;
   let plane_dist = abs(dot(world, lab.planar_plane.xyz) + lab.planar_plane.w);
   let inner_dist = select(0.12, 1.5, planar_is_water);
   let max_dist = select(0.35, 4.0, planar_is_water);
   let normal_align = abs(dot(normal, lab.planar_plane.xyz));
   planar_weight = (1.0 - smoothstep(inner_dist, max_dist, plane_dist)) * smoothstep(0.85, 0.94, normal_align);
   if planar_weight > 0.001 {
     var refl_uv = frag_pos / max(lab.viewport_wind.xy, vec2<f32>(1.0));
     if planar_is_water {
       let t = lab.eye_time.w;
       let ripple = lab.planar_reflection.z;
       refl_uv += vec2<f32>(
         sin(world.x * 1.3 + t * 2.4) * cos(world.z * 1.1 - t * 1.9),
         cos(world.z * 1.4 + t * 2.1) * sin(world.x * 0.9 + t * 1.7),
       ) * ripple;
     }
     refl_uv = clamp(refl_uv, vec2<f32>(0.002), vec2<f32>(0.998));
     planar_rgb = textureSampleLevel(planar_reflection_texture, planar_reflection_sampler, refl_uv, 0.0).rgb;
     if lab.viewport_wind.w != 0.0 {
       planar_rgb = select(planar_rgb * 12.92, 1.055 * pow(max(planar_rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, planar_rgb > vec3<f32>(0.0031308));
     }
   }
 }
 if planar_weight <= 0.001 && mat.env_params.x > 0.5 {
   let env_mode = u32(round(max(mat.env_params.y, 0.0)));
   let env_blend = u32(round(max(mat.env_params.z, 0.0)));
   let env_scale = select(mat.env_params.w, 2.8284271, abs(mat.env_params.w) < 1e-5);
   let env_ofs = mat.flags.zw;
   var env_uv = vec2<f32>(0.5, 0.5);
   if env_mode == 0u {
     // ENVMODE_REFLECT_Z (LS3DF.dll 0x10067d20 parabolic sphere-map)
     let denom_sq = 1.0 + r.z;
     if denom_sq >= 1e-6 {
       let inv = 1.0 / (sqrt(denom_sq) * env_scale);
       env_uv = vec2<f32>(r.x * inv + 0.5 + env_ofs.x, -r.y * inv + 0.5 + env_ofs.y);
     } else {
       env_uv = vec2<f32>(0.5 + env_ofs.x, 0.5 + env_ofs.y);
     }
   } else if env_mode == 1u {
     // ENVMODE_REFLECT_Y (LS3DF.dll 0x10067d20 parabolic sphere-map)
     let denom_sq = 1.0 + r.y;
     if denom_sq >= 1e-6 {
       let inv = 1.0 / (sqrt(denom_sq) * env_scale);
       env_uv = vec2<f32>(r.x * inv + 0.5 + env_ofs.x, r.z * inv + 0.5 + env_ofs.y);
     } else {
       env_uv = vec2<f32>(0.5 + env_ofs.x, 0.5 + env_ofs.y);
     }
   } else if env_mode == 2u {
     // ENVMODE_PROJECT_Y (RS_ENVMAP_SCALE * env_scale * sqrt(2)/4)
     let k = env_scale * 0.3535534;
     env_uv = vec2<f32>(world.x * k, world.z * k);
   } else if env_mode == 3u {
     // ENVMODE_PROJECT_X
     let k = env_scale * 0.3535534;
     env_uv = vec2<f32>(world.y * k, world.z * k);
   } else {
     // ENVMODE_PROJECT_Z (4u)
     let k = env_scale * 0.3535534;
     env_uv = vec2<f32>(world.x * k, world.y * k);
   }
   let env_sample = textureSampleLevel(env_texture, env_sampler, env_uv, 0.0);
   let scene_light = clamp(lab.sun_direction_ambient.w * 0.85 + lab.sun_color_intensity.w * 0.55, 0.22, 1.0);
   let env_tex_rgb = env_sample.rgb * mat.reflection.rgb * scene_light;
   let factor = clamp(strength, 0.0, 1.0);
   var out_rgb = base_rgb;
   if env_blend == 2u {
     // ENVBLEND_ALPHA (D3DTOP_BLENDCURRENTALPHA: Stage-0 diffuse alpha)
     out_rgb = mix(base_rgb, env_tex_rgb, clamp(base_alpha, 0.0, 1.0));
   } else if env_blend == 3u {
     // ENVBLEND_MODULATE (D3DTOP_MODULATE)
     out_rgb = base_rgb * env_tex_rgb;
   } else if env_blend == 4u {
     // ENVBLEND_MODULATE2X (D3DTOP_MODULATE2X)
     out_rgb = clamp(base_rgb * env_tex_rgb * 2.0, vec3<f32>(0.0), vec3<f32>(1.0));
   } else if env_blend == 5u {
     // ENVBLEND_ADD (D3DTOP_ADD)
     out_rgb = base_rgb + env_tex_rgb;
   } else {
     // ENVBLEND_FACTOR (1u default)
     out_rgb = mix(base_rgb, env_tex_rgb, factor);
   }
   return clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
 }
 let horizon = lab.fog_color_start.rgb;
 let zenith = mix(vec3<f32>(0.24, 0.38, 0.58), horizon, 0.25);
 let ground = vec3<f32>(0.14, 0.13, 0.12);
 let up_t = clamp(r.y, 0.0, 1.0);
 let down_t = clamp(-r.y, 0.0, 1.0);
 let sky_env = mix(horizon, zenith, pow(up_t, 0.65));
 let ground_env = mix(horizon * 0.55, ground, pow(down_t, 0.55));
 var env_rgb = mix(ground_env, sky_env, smoothstep(-0.08, 0.08, r.y));
 var planar_mirror_weight = 0.0;
 if planar_weight > 0.001 {
   let blend_cap = select(0.95, 0.85, planar_is_water);
   env_rgb = mix(env_rgb, clamp(planar_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), blend_cap * planar_weight);
   if !planar_is_water {
     planar_mirror_weight = planar_weight;
   }
 }
 let sun_raw = lab.sun_direction_ambient.xyz;
 let sun_len = length(sun_raw);
 let sun_dir = select(vec3<f32>(0.0, 1.0, 0.0), sun_raw / max(sun_len, 0.0001), sun_len > 0.0001);
 let sun_spec = pow(max(dot(r, sun_dir), 0.0), 28.0);
 let sun_glint = lab.sun_color_intensity.rgb * (lab.sun_color_intensity.w * sun_spec * strength) * mat.reflection.rgb;
 let ndotv = clamp(dot(normal, v), 0.0, 1.0);
 let fresnel_base = 0.25 + 0.75 * pow(1.0 - ndotv, 3.0);
 let fresnel = mix(fresnel_base, 1.0, planar_mirror_weight);
 let mix_cap = mix(0.92, 0.95, planar_mirror_weight);
 let mix_factor = clamp(strength * fresnel, 0.0, mix_cap);
 let rgb = mix(base_rgb, env_rgb * mat.reflection.rgb, mix_factor) + sun_glint;
 return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_dynamic_mesh_lighting(input: Output, normal: vec3<f32>, base_rgb: vec3<f32>, mat: MaterialParameters) -> vec3<f32> {
 if lab.water_uv_scroll.w < 0.5 || mat.cutoff.y != 0.0 {
   return base_rgb;
 }
 if lab.controls.x != 0.0 && lab.controls.w != 0.0 {
   return base_rgb;
 }
 let amb = lab.sun_direction_ambient.w;
 if dot(input.normal, input.normal) <= 1e-4 {
   let fallback_irr = clamp(
     vec3<f32>(amb * 0.78) + lab.sun_color_intensity.rgb * (min(lab.sun_color_intensity.w, 1.0) * 0.30),
     vec3<f32>(0.06),
     vec3<f32>(1.15),
   );
   return clamp(base_rgb * fallback_irr, vec3<f32>(0.0), vec3<f32>(1.0));
 }
 let sky_tint = mix(
   vec3<f32>(0.88, 0.94, 1.05),
   clamp(lab.fog_color_start.rgb * 1.35 + vec3<f32>(0.25), vec3<f32>(0.5), vec3<f32>(1.15)),
   0.35,
 );
 let ground_tint = vec3<f32>(0.52, 0.48, 0.44);
 let sky_amb = sky_tint * (amb * 0.95);
 let ground_amb = ground_tint * (amb * 0.62);
 let hemi = mix(ground_amb, sky_amb, clamp(normal.y * 0.5 + 0.5, 0.0, 1.0));
 let sun_raw = lab.sun_direction_ambient.xyz;
 let sun_len = length(sun_raw);
 let sun_dir = select(vec3<f32>(0.0, 1.0, 0.0), sun_raw / max(sun_len, 0.0001), sun_len > 0.0001);
 let ndotl = max(dot(normal, sun_dir), 0.0);
 let sun_scale = min(lab.sun_color_intensity.w, 1.0) + max(lab.sun_color_intensity.w - 1.0, 0.0) * 0.25;
 let direct = lab.sun_color_intensity.rgb * (sun_scale * 0.72 * ndotl);
 let irradiance = clamp(hemi + direct, vec3<f32>(0.0), vec3<f32>(1.35));
 return clamp(base_rgb * irradiance, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn shade_original(input: Output) -> vec4<f32> {
 let mat = effective_material(input.draw_id);
 let normal = surface_normal(input);
 let base = original_color(input, normal, mat);
 var surface_rgb = apply_dynamic_mesh_lighting(input, normal, base.rgb, mat);
 if lab.shadow_params.x > 0.5 {
   var shadow_scale = 1.0;
   if mat.cutoff.y == 1.0 {
     let lm_luma = dot(surface_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
     shadow_scale = mix(0.35, 0.65, clamp((lm_luma - 0.15) / 0.50, 0.0, 1.0));
   }
   surface_rgb *= sample_sun_shadow(input.world, shadow_scale);
 }
 surface_rgb = apply_projectors(input.world, normal, surface_rgb);
 surface_rgb = apply_dynamic_lights(input.world, normal, surface_rgb);
 surface_rgb = apply_reflection(input.world, normal, surface_rgb, base.a, input.position.xy, mat);
 return lab_color(input, vec4<f32>(surface_rgb, base.a), normal, mat.flags.x > 0.5);
}

@fragment fn fragment_original(input: Output) -> @location(0) vec4<f32> {
 if lab.planar_reflection.w > 0.5 && (dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 0.0 { discard; }
 return shade_original(input);
}

// An sRGB attachment encodes shader RGB on write. Decode the original code
// values here so opaque Original draws retain their source color bytes.
@fragment fn fragment_original_srgb(input: Output) -> @location(0) vec4<f32> {
 if lab.planar_reflection.w > 0.5 && (dot(input.world, lab.planar_plane.xyz) + lab.planar_plane.w) < 0.0 { discard; }
 let color = shade_original(input);
 let rgb = select(color.rgb / 12.92, pow((color.rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), color.rgb > vec3<f32>(0.04045));
 return vec4<f32>(rgb, color.a);
}

// Legacy menu canvases are authored in sRGB. Canonical D3D8-like scene targets
// store normalized RGB without framebuffer encoding, so restore canvas bytes
// before alpha compositing onto that target.
@fragment fn fragment_overlay_unorm(input: Output) -> @location(0) vec4<f32> {
 let color = textureSample(color_texture, color_sampler, input.uv);
 let encoded = select(color.rgb * 12.92, 1.055 * pow(color.rgb, vec3<f32>(1.0 / 2.4)) - 0.055, color.rgb > vec3<f32>(0.0031308));
 return vec4<f32>(encoded, color.a);
}


// Procedural screen-space precipitation is a host visual preview only. It has
// no collision, world particle lifetime, audio, or native weather state.
@vertex fn vertex_weather(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
 let x = f32((index << 1u) & 2u);
 let y = f32(index & 2u);
 return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}
fn weather_hash(cell: vec2<f32>) -> f32 {
 return fract(sin(dot(cell, vec2<f32>(127.1, 311.7))) * 43758.5453);
}
@fragment fn fragment_weather(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
 let snow = lab.fog.z == 2.0;
 let time = lab.eye_time.w;
 var alpha = 0.0;
 // Two deterministic layers keep the preview inexpensive and reproducible.
 for (var layer = 0u; layer < 2u; layer += 1u) {
   let scale = 1.0 + f32(layer) * 0.6;
   let size = select(vec2<f32>(32.0, 54.0), vec2<f32>(27.0), snow) * scale;
   let speed = select(240.0, 24.0, snow) / scale;
   let drift = lab.viewport_wind.z * time * 18.0;
   let p = (position.xy + vec2<f32>(drift, -time * speed)) / size;
   let cell = floor(p);
   let seed = weather_hash(cell + vec2<f32>(f32(layer) * 73.0));
   let local = fract(p) - vec2<f32>(0.5);
   let center = (vec2<f32>(seed, weather_hash(cell + vec2<f32>(19.0))) - vec2<f32>(0.5)) * 0.4;
   let q = (local - center) * size;
   var coverage = 0.0;
   if snow {
     let sway = sin(time * 0.8 + seed * 6.283) * 3.0;
     coverage = 1.0 - smoothstep(1.0 * scale, 2.7 * scale, length(q - vec2<f32>(sway, 0.0)));
   } else {
     let slant = q.x + q.y * lab.viewport_wind.z * 0.25;
     coverage = (1.0 - smoothstep(0.3, 1.0, abs(slant))) * (1.0 - smoothstep(5.0, 13.0, abs(q.y)));
   }
   if seed > lab.fog.w { coverage = 0.0; }
   alpha = max(alpha, coverage * select(0.45, 0.8, snow));
 }
 var color = select(vec3<f32>(0.65, 0.78, 0.9), vec3<f32>(0.95, 0.97, 1.0), snow);
 // Match code values on both sRGB presentation and normalized capture targets.
 if lab.viewport_wind.w != 0.0 {
   color = select(color / 12.92, pow((color + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), color > vec3<f32>(0.04045));
 }
 return vec4<f32>(color, alpha);
}

// Z-buffered 3D world FX quads (fireballs, flames, smoke, muzzle stars, tracers, tumbling solids).
struct WorldFxOutput {
 @builtin(position) position: vec4<f32>,
 @location(0) uv: vec2<f32>,
 @location(1) color: vec4<f32>,
 @location(2) kind_phase: vec2<f32>,
};
@vertex fn vertex_world_fx(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @location(2) color: vec4<f32>,
 @location(3) kind_phase: vec2<f32>,
) -> WorldFxOutput {
 var result: WorldFxOutput;
 result.position = camera.view_projection * vec4<f32>(position, 1.0);
 result.uv = uv;
 result.color = color;
 result.kind_phase = kind_phase;
 return result;
}
@fragment fn fragment_world_fx(input: WorldFxOutput) -> @location(0) vec4<f32> {
 let kind = u32(round(max(input.kind_phase.x, 0.0)));
 let phase = input.kind_phase.y;
 let p = input.uv * 2.0 - vec2<f32>(1.0);
 var rgb = input.color.rgb;
 var alpha = 0.0;
 if kind == 0u {
   // Glow: hot radial core + softer outer halo.
   let r = length(p);
   let core = exp(-r * r * 3.5);
   let halo = exp(-r * r * 1.4) * (1.0 - smoothstep(0.15, 1.0, r));
   let mask = clamp(core * 0.85 + halo * 0.55, 0.0, 1.0) * (1.0 - smoothstep(0.85, 1.0, r));
   rgb = mix(input.color.rgb, max(input.color.rgb, vec3<f32>(1.0, 0.96, 0.85)), core * 0.7);
   alpha = input.color.a * mask;
 } else if kind == 1u {
   // Flame: flickering multi-tongue teardrop with hot yellow-white core.
   let y = input.uv.y;
   let sway = sin(phase * 3.0 + y * 5.5) * 0.14 * y + sin(phase * 5.2 - y * 8.0) * 0.06 * y;
   let x = (input.uv.x - 0.5) * 2.0 - sway;
   let base_round = smoothstep(0.0, 0.18, y);
   let tip_taper = pow(max(1.0 - y, 0.0), 0.72);
   let tongues = 0.82 + 0.18 * sin(input.uv.x * 12.566 + phase * 4.0 + y * 3.0) * y;
   let width = max(0.05, 0.88 * base_round * tip_taper * tongues);
   let d = abs(x) / width;
   let shape = (1.0 - smoothstep(0.15, 1.0, d)) * (1.0 - smoothstep(0.78, 1.0, y)) * smoothstep(0.0, 0.12, y);
   let core_dist = length(vec2<f32>(x * 1.35, (y - 0.30) * 1.7));
   let core = exp(-core_dist * core_dist * 4.5);
   let edge_rgb = input.color.rgb * vec3<f32>(1.0, 0.45, 0.15);
   let mid_rgb = mix(edge_rgb, input.color.rgb, (1.0 - smoothstep(0.25, 1.0, d)) * (1.0 - y * 0.4));
   rgb = mix(mid_rgb, vec3<f32>(1.0, 0.98, 0.82), clamp(core * 0.85, 0.0, 1.0));
   alpha = input.color.a * shape;
 } else if kind == 2u {
   // Smoke: soft multi-lobe billowing cloud puff.
   let d0 = length(p) / 0.72;
   let d1 = length(p - vec2<f32>(0.26 * cos(phase), 0.22 * sin(phase))) / 0.56;
   let d2 = length(p - vec2<f32>(-0.28 * cos(phase + 2.1), 0.24 * sin(phase + 2.1))) / 0.54;
   let d3 = length(p - vec2<f32>(0.20 * cos(phase + 4.2), -0.24 * sin(phase + 4.2))) / 0.52;
   let d = min(min(d0, d1), min(d2, d3));
   let puff = (1.0 - smoothstep(0.18, 1.0, d)) * (1.0 - smoothstep(0.75, 1.0, length(p)));
   let shade = 0.85 + 0.15 * clamp(p.y * 0.5 + 0.5, 0.0, 1.0);
   rgb = input.color.rgb * shade;
   alpha = input.color.a * puff;
 } else if kind == 3u {
   // MuzzleStar: crisp 8-point fiery gun barrel flash star + hot center.
   let r = length(p);
   let angle = select(atan2(p.y, p.x), 0.0, r < 0.0001) + phase;
   let primary = pow(abs(cos(angle * 2.0)), 6.0);
   let secondary = pow(abs(cos(angle * 2.0 + 0.785398)), 8.0) * 0.65;
   let star_radius = 0.28 + 0.70 * max(primary, secondary);
   let star = 1.0 - smoothstep(star_radius * 0.25, star_radius, r);
   let core = exp(-r * r * 14.0);
   let mask = clamp(max(star * 0.9, core), 0.0, 1.0) * (1.0 - smoothstep(0.85, 1.0, r));
   rgb = mix(input.color.rgb, vec3<f32>(1.0, 0.98, 0.90), clamp(core * 0.9, 0.0, 1.0));
   alpha = input.color.a * mask;
 } else if kind == 4u {
   // Tracer: bright thin streak along UV.x with tapered ends and hot center core along UV.y.
   let along = input.uv.x;
   let across = abs(input.uv.y - 0.5) * 2.0;
   let ends = smoothstep(0.0, 0.12, along) * (1.0 - smoothstep(0.82, 1.0, along));
   let core = exp(-across * across * 9.0);
   let halo = 1.0 - smoothstep(0.0, 1.0, across);
   let mask = clamp((core * 0.85 + halo * 0.35) * ends, 0.0, 1.0);
   rgb = mix(input.color.rgb, vec3<f32>(1.0, 0.98, 0.92), core * 0.75);
   alpha = input.color.a * mask;
 } else if kind == 5u {
   // Solid: crisp rounded capsule/silhouette for 3D tumbling casings, bottles, grenades.
   let q = abs(p) - vec2<f32>(0.55, 0.55);
   let sdf = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - 0.35;
   let mask = 1.0 - smoothstep(-0.08, 0.04, sdf);
   let hl = exp(-length(p - vec2<f32>(-0.22, 0.28)) * 4.0) * 0.35;
   rgb = clamp(input.color.rgb * (0.85 + 0.15 * clamp(p.y * 0.5 + 0.5, 0.0, 1.0)) + vec3<f32>(hl), vec3<f32>(0.0), vec3<f32>(1.0));
   alpha = input.color.a * mask;
 } else if kind == 6u {
   // Shadow: projected soft ground contact shadow (vehicle rounded-rect when phase >= 0.5, elliptical human/object when phase < 0.5).
   var mask = 0.0;
   if phase >= 0.5 {
     let d = length(max(abs(p) - vec2<f32>(0.58, 0.72), vec2<f32>(0.0)));
     let quad_fade = 1.0 - smoothstep(0.90, 1.0, max(abs(p.x), abs(p.y)));
     let core_weight = 0.85 + 0.15 * exp(-dot(p, p) * 1.5);
     mask = (1.0 - smoothstep(0.04, 0.34, d)) * quad_fade * core_weight;
   } else {
     let r = length(p);
     mask = exp(-dot(p, p) * 2.4) * (1.0 - smoothstep(0.20, 1.0, r));
   }
   rgb = input.color.rgb;
   alpha = clamp(input.color.a * mask, 0.0, 0.85);
 } else if kind == 7u {
   // GlassShard (kind == 7u): sharp asymmetric tumbling reflective glass shard with cyan-white specular glint.
   let c = cos(phase);
   let s = sin(phase);
   let rp = vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
   let e0 = dot(rp, vec2<f32>(0.853, 0.522)) - 0.44;
   let e1 = dot(rp, vec2<f32>(0.702, -0.712)) - 0.38;
   let e2 = dot(rp, vec2<f32>(-0.821, 0.571)) - 0.36;
   let e3 = dot(rp, vec2<f32>(-0.451, -0.893)) - 0.52;
   let shard_sdf = max(max(e0, e1), max(e2, e3));
   let mask = 1.0 - smoothstep(-0.04, 0.03, shard_sdf);
   let diag = abs(rp.x * 0.72 + rp.y * 0.69 - 0.08 * sin(phase * 2.0));
   let streak = exp(-diag * diag * 42.0);
   let rim = smoothstep(-0.16, -0.01, shard_sdf) * 0.45;
   let glint = clamp(streak * 0.90 + rim, 0.0, 1.0);
   rgb = mix(input.color.rgb, vec3<f32>(1.0, 1.0, 1.0), glint);
   alpha = clamp(input.color.a * mask * (0.72 + 0.28 * glint), 0.0, 1.0);
 } else if kind == 8u {
   // HeadlightCone: soft twin-beam trapezoidal road cone expanding along uv.y with quadratic falloff.
   let y = clamp(input.uv.y, 0.0, 1.0);
   let x = input.uv.x * 2.0 - 1.0;
   let half_w = mix(0.28, 0.98, y);
   let beam_sep = mix(0.22, 0.34, y);
   let beam_w = mix(0.20, 0.56, y);
   let left_d = abs(x + beam_sep) / max(beam_w, 0.001);
   let right_d = abs(x - beam_sep) / max(beam_w, 0.001);
   let left_beam = 1.0 - smoothstep(0.15, 1.0, left_d);
   let right_beam = 1.0 - smoothstep(0.15, 1.0, right_d);
   let cone_d = abs(x) / max(half_w, 0.001);
   let cone_fill = (1.0 - smoothstep(0.20, 1.0, cone_d)) * 0.45;
   let near_fade = smoothstep(0.0, 0.08, y);
   let dist_atten = (1.0 - y) * (1.0 - y);
   let mask = clamp((max(left_beam, right_beam) * 0.85 + cone_fill) * near_fade * dist_atten, 0.0, 1.0);
   rgb = mix(input.color.rgb, vec3<f32>(1.0, 0.98, 0.90), clamp(dist_atten * 0.35, 0.0, 0.35));
   alpha = input.color.a * mask;
 } else if kind == 9u {
   // Decal: charred scorch / tire skid mark radial decal with organic edge.
   let r = length(p);
   let angle = select(atan2(p.y, p.x), 0.0, r < 0.0001) + phase;
   let irregularity = 0.86 + 0.10 * sin(angle * 5.0 + phase) + 0.06 * cos(angle * 9.0 - phase * 1.7);
   let d = r / max(irregularity, 0.1);
   let core = exp(-d * d * 3.2);
   let outer = 1.0 - smoothstep(0.25, 0.98, d);
   let edge_fade = 1.0 - smoothstep(0.82, 1.0, r);
   let mask = clamp((core * 0.55 + outer * 0.65) * edge_fade, 0.0, 1.0);
   let soot_ring = smoothstep(0.25, 0.75, d);
   rgb = mix(input.color.rgb * 0.55, input.color.rgb, soot_ring);
   alpha = clamp(input.color.a * mask, 0.0, 0.90);
 } else {
   // Lensflare (kind == 10u): 6-point diffraction starburst + warm corona halo + hot center core.
   let r = length(p);
   let angle = select(atan2(p.y, p.x), 0.0, r < 0.0001) + phase;
   let rays = pow(abs(cos(angle * 3.0)), 14.0);
   let ray_len = 1.0 - smoothstep(0.05, 0.98, r);
   let starburst = rays * ray_len * 0.75;
   let corona = exp(-r * r * 3.8) * (1.0 - smoothstep(0.20, 1.0, r)) * 0.65;
   let core = exp(-r * r * 24.0);
   let outer_fade = 1.0 - smoothstep(0.88, 1.0, r);
   let mask = clamp((core + corona + starburst) * outer_fade, 0.0, 1.0);
   rgb = mix(input.color.rgb, vec3<f32>(1.0, 0.99, 0.94), clamp(core * 0.92 + starburst * 0.3, 0.0, 1.0));
   alpha = input.color.a * mask;
 }
 if alpha < 0.002 { discard; }
 var out_rgb = max(rgb, vec3<f32>(0.0));
 if lab.viewport_wind.w != 0.0 {
   out_rgb = select(out_rgb / 12.92, pow((out_rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), out_rgb > vec3<f32>(0.04045));
 }
 return vec4<f32>(out_rgb, clamp(alpha, 0.0, 1.0));
}

// Textured & animated 3D world FX sprites (smoke sheets, explosion sprites, decals, particle atlases).
struct TexturedWorldFxOutput {
 @builtin(position) position: vec4<f32>,
 @location(0) uv: vec2<f32>,
 @location(1) color: vec4<f32>,
 @location(2) world: vec3<f32>,
 @location(3) blend_flag: f32,
};
@vertex fn vertex_world_fx_textured(
 @location(0) position: vec3<f32>,
 @location(1) uv: vec2<f32>,
 @location(2) color: vec4<f32>,
 @location(3) blend_flag: f32,
) -> TexturedWorldFxOutput {
 var result: TexturedWorldFxOutput;
 result.position = camera.view_projection * vec4<f32>(position, 1.0);
 result.uv = uv;
 result.color = color;
 result.world = position;
 result.blend_flag = blend_flag;
 return result;
}
@fragment fn fragment_world_fx_textured(input: TexturedWorldFxOutput) -> @location(0) vec4<f32> {
 let sampled = textureSample(color_texture, color_sampler, input.uv) * input.color;
 if sampled.a < 0.002 { discard; }
 var rgb = sampled.rgb;
 let is_additive = input.blend_flag > 0.5;
 if lab.controls.x != 0.0 {
   if lab.fog.y != 0.0 {
     let dist = length(input.world - lab.eye_time.xyz);
     let fog_t = compute_fog_factor(dist);
     if is_additive {
       rgb *= (1.0 - fog_t);
     } else {
       rgb = mix(rgb, lab.fog_color_start.rgb, fog_t);
     }
   }
   if lab.layered_fog_heights_enabled.z != 0.0 {
     let bottom_y = lab.layered_fog_heights_enabled.x;
     let top_y = lab.layered_fog_heights_enabled.y;
     let density = lab.layered_fog_color_density.w;
     let span = max(top_y - bottom_y, 0.001);
     let height_t = clamp((top_y - input.world.y) / span, 0.0, 1.0);
     let dist = length(input.world - lab.eye_time.xyz);
     let layer_t = clamp(1.0 - exp(-dist * density * height_t), 0.0, 1.0);
     if is_additive {
       rgb *= (1.0 - layer_t);
     } else {
       rgb = mix(rgb, lab.layered_fog_color_density.rgb, layer_t);
     }
   }
 }
 var out_rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
 if lab.viewport_wind.w != 0.0 {
   out_rgb = select(out_rgb / 12.92, pow((out_rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), out_rgb > vec3<f32>(0.04045));
 }
 return vec4<f32>(out_rgb, clamp(sampled.a, 0.0, 1.0));
}
