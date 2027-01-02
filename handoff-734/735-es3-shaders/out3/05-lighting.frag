#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

#define M_PI            3.1415926535897931
#define M_HPI           1.5707963267948966
#define M_TAU           6.2831853071795862
#define M_INV_PI        0.3183098861837907
#define M_PHI           1.6180339887498949
#define M_PHI_FRAC      0.6180339887498949
#define M_GOLDEN_ANGLE  2.3999632297286535
float M_Pow5(float x)
{
float x2 = x * x;
return x2 * x2 * x;
}
vec3 M_QuatRotate(vec4 q, vec3 v)
{
vec3 t = 2.0 * cross(q.xyz, v);
return v + q.w * t + cross(q.xyz, t);
}
vec4 M_QuatMul(vec4 a, vec4 b)
{
return vec4(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz));
}
vec4 M_QuatConj(vec4 q)
{
return vec4(-q.xyz, q.w);
}
mat3 M_OrthonormalBasis(vec3 n)
{
float sgn = n.z >= 0.0 ? 1.0 : -1.0;
float a = -1.0 / (sgn + n.z);
float b = n.x * n.y * a;
vec3 t = vec3(1.0 + sgn * n.x * n.x * a, sgn * b, -sgn * n.x);
vec3 bt = vec3(b, sgn + n.y * n.y * a, -n.y);
return mat3(t, bt, n);
}
vec2 M_OctahedronWrap(vec2 val)
{
return (1.0 - abs(val.yx)) * mix(vec2(-1.0), vec2(1.0), vec2(greaterThanEqual(val.xy, vec2(0.0))));
}
vec3 M_DecodeOctahedral(vec2 encoded)
{
encoded = encoded * 2.0 - 1.0;
vec3 normal;
normal.z  = 1.0 - abs(encoded.x) - abs(encoded.y);
normal.xy = normal.z >= 0.0 ? encoded.xy : M_OctahedronWrap(encoded.xy);
return normalize(normal);
}
vec2 M_EncodeOctahedral(vec3 normal)
{
normal /= abs(normal.x) + abs(normal.y) + abs(normal.z);
normal.xy = normal.z >= 0.0 ? normal.xy : M_OctahedronWrap(normal.xy);
normal.xy = normal.xy * 0.5 + 0.5;
return normal.xy;
}
vec3 M_NormalScale(vec3 normal, float scale)
{
normal.xy *= scale;
normal.z = sqrt(1.0 - clamp(dot(normal.xy, normal.xy), 0.0, 1.0));
return normal;
}
float M_HashIGN(vec2 pos)
{
const vec3 magic = vec3(0.06711056, 0.00583715, 52.9829189);
return fract(magic.z * fract(dot(pos, magic.xy)));
}
float M_HashIGN(vec2 pos, int frame)
{
return M_HashIGN(pos + 5.588238 * float(frame));
}
vec2 M_Hammersley(uint i, uint n)
{
uint bits = (i << 16u) | (i >> 16u);
bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
return vec2(float(i) / float(n), float(bits) * 2.3283064365386963e-10);
}
float PBR_D_GGX(float NoH, float roughness)
{
float a2 = roughness * roughness;
float f  = (NoH * a2 - NoH) * NoH + 1.0;
return a2 / (M_PI * f * f);
}
float PBR_V_SmithGGXCorrelated(float NoV, float NoL, float roughness)
{
float a2   = roughness * roughness;
float GGXV = NoL * sqrt(NoV * NoV * (1.0 - a2) + a2);
float GGXL = NoV * sqrt(NoL * NoL * (1.0 - a2) + a2);
return 0.5 / max(GGXV + GGXL, 1e-5);
}
vec3 PBR_F_Schlick(const vec3 f0, float f90, float VoH)
{
return f0 + (f90 - f0) * M_Pow5(1.0 - VoH);
}
vec3 PBR_F_Schlick(const vec3 f0, float VoH)
{
float f = M_Pow5(1.0 - VoH);
return f + f0 * (1.0 - f);
}
float PBR_F_Schlick(float f0, float f90, float VoH)
{
return f0 + (f90 - f0) * M_Pow5(1.0 - VoH);
}
float PBR_Fd_Burley(float roughness, float NoV, float NoL, float LoH)
{
float f90 = 0.5 + 2.0 * roughness * LoH * LoH;
float lightScatter = PBR_F_Schlick(1.0, f90, NoL);
float viewScatter  = PBR_F_Schlick(1.0, f90, NoV);
return lightScatter * viewScatter * (1.0 / M_PI);
}
vec3 PBR_F0(float metallic, float specular, vec3 albedo)
{
float dielectric = 0.16 * specular * specular;
return mix(vec3(dielectric), albedo, vec3(metallic));
}
in vec2 vTexCoord;
layout(location = 0) out vec4 FragRadiance;
layout(location = 1) out vec4 FragSpecular;
uniform sampler2D uAlbedoTex;
uniform sampler2D uNormalTex;
uniform sampler2D uDepthTex;
uniform sampler2D uOrmTex;
uniform sampler2DArrayShadow uShadowTex;
struct Frame {
vec2 screenSize;
vec2 texelSize;
vec2 targetSize;
vec2 uvScale;
float time;
int frameIndex;
float deltaTime;
int jitterIndex;
};
layout(std140) uniform FrameBlock {
Frame uFrame;
};
vec2 F_RegionSize(sampler2D tex, int lod)
{
return max(floor(vec2(textureSize(tex, lod)) * uFrame.uvScale + 1e-3), vec2(1.0));
}
vec2 F_RegionSize(sampler2D tex)
{
return F_RegionSize(tex, 0);
}
vec2 F_TexCoord(sampler2D tex, vec2 screenCoord)
{
return screenCoord * F_RegionSize(tex) / vec2(textureSize(tex, 0));
}
vec2 F_ClampTexCoord(sampler2D tex, vec2 texCoord)
{
vec2 size = vec2(textureSize(tex, 0));
return clamp(texCoord, 0.5 / size, (F_RegionSize(tex) - 0.5) / size);
}
vec2 F_TexCoordClamped(sampler2D tex, vec2 screenCoord)
{
return F_ClampTexCoord(tex, F_TexCoord(tex, screenCoord));
}
uniform sampler2D uClusterDataTex;
uniform usampler2D uClusterTableTex;
uniform usampler2D uClusterIndexTex;
int C_GetIndex(int entry)
{
return int(texelFetch(uClusterIndexTex, ivec2((entry) % 1024, (entry) / 1024), 0).r);
}
ivec2 C_GetTile(ivec4 grid, vec2 screenCoord)
{
return clamp(ivec2(screenCoord * vec2(grid.xy)), ivec2(0), grid.xy - 1);
}
int C_GetSlice(ivec4 grid, vec2 slice, float linearDepth)
{
float d = (grid.w != 0) ? log(max(linearDepth, 1e-6)) : linearDepth;
return int(floor(d * slice.x + slice.y));
}
#define LIGHT_DIR   0
#define LIGHT_SPOT  1
#define LIGHT_OMNI  2
#define L_TEXEL_POSITION    0
#define L_TEXEL_DIRECTION   1
#define L_TEXEL_COLOR       2
#define L_TEXEL_CONE        3
layout(std140) uniform LightBlock {
ivec4 uLightGrid;
ivec4 uLightList;
ivec2 uLightDir;
vec2 uLightSlice;
};
struct Light {
vec3 position;
float range;
vec3 direction;
float falloff;
vec3 color;
float specular;
float coneScale;
float coneOffset;
float fogEnergy;
int shadow;
};
struct Shadow {
float radius;
float opacity;
float depthBias;
float slopeBias;
int type;
float tileExtent;
vec2 depthProj;
int tiles;
vec4 viewProj[4];
};
vec4 L_GetLightTexel(int index, int texel)
{
return texelFetch(uClusterDataTex, ivec2((index * 4 + texel) % 1024, (index * 4 + texel) / 1024), 0);
}
Light L_GetLight(int index)
{
vec4 position = L_GetLightTexel(index, L_TEXEL_POSITION);
vec4 direction = L_GetLightTexel(index, L_TEXEL_DIRECTION);
vec4 color = L_GetLightTexel(index, L_TEXEL_COLOR);
vec4 cone = L_GetLightTexel(index, L_TEXEL_CONE);
Light light;
light.position = position.xyz;
light.range = position.w;
light.direction = direction.xyz;
light.falloff = direction.w;
light.color = color.rgb;
light.specular = color.w;
light.coneScale = cone.x;
light.coneOffset = cone.y;
light.fogEnergy = cone.z;
light.shadow = int(cone.w);
return light;
}
Shadow L_GetShadow(int texel)
{
vec4 t0 = texelFetch(uClusterDataTex, ivec2((texel + 0) % 1024, (texel + 0) / 1024), 0);
vec4 t1 = texelFetch(uClusterDataTex, ivec2((texel + 1) % 1024, (texel + 1) / 1024), 0);
Shadow shadow;
shadow.radius = t0.x;
shadow.opacity = t0.y;
shadow.depthBias = t0.z;
shadow.slopeBias = t0.w;
shadow.type = int(t1.x);
shadow.tileExtent = t1.y;
shadow.depthProj = t1.zw;
shadow.tiles = texel + 2;
if (shadow.type != LIGHT_OMNI)
{
for (int i = 0; i < 4; i++) shadow.viewProj[i] = texelFetch(uClusterDataTex, ivec2((shadow.tiles + 1 + i) % 1024, (shadow.tiles + 1 + i) / 1024), 0);
}
return shadow;
}
vec4 L_GetShadowTile(Shadow shadow, int face)
{
return texelFetch(uClusterDataTex, ivec2((shadow.tiles + face) % 1024, (shadow.tiles + face) / 1024), 0);
}
ivec3 L_GetClusterLights(vec2 screenCoord, int slice)
{
ivec2 xy = C_GetTile(uLightGrid, screenCoord);
uvec2 cluster = texelFetch(uClusterTableTex, ivec2((xy.x + uLightGrid.x * (xy.y + uLightGrid.y * slice)) % 1024, (xy.x + uLightGrid.x * (xy.y + uLightGrid.y * slice)) / 1024), 0).rg;
return ivec3(cluster.x, cluster.y & 0xFFFFu, cluster.y >> 16u);
}
ivec3 L_GetColumnLights(vec2 screenCoord)
{
ivec2 xy = C_GetTile(uLightGrid, screenCoord);
uvec2 column = texelFetch(uClusterTableTex, ivec2((uLightGrid.x * uLightGrid.y * uLightGrid.z + xy.x + uLightGrid.x * xy.y) % 1024, (uLightGrid.x * uLightGrid.y * uLightGrid.z + xy.x + uLightGrid.x * xy.y) / 1024), 0).rg;
return ivec3(column.x, column.y & 0xFFFFu, column.y >> 16u);
}
ivec3 L_GetLocalLights(vec2 screenCoord, float linearDepth)
{
if (uLightGrid.x == 0) return uLightList.xyz;
int slice = C_GetSlice(uLightGrid, uLightSlice, linearDepth);
if (slice < 0 || slice >= uLightGrid.z) return ivec3(0);
return L_GetClusterLights(screenCoord, slice);
}
vec3 L_Diffuse(float roughness, float NoV, float NoL, float LoH)
{
return vec3(PBR_Fd_Burley(roughness, NoV, NoL, LoH) * NoL);
}
vec3 L_Specular(vec3 F0, float roughness, float NoV, float NoL, float NoH, float LoH)
{
roughness = max(roughness, 0.045);
float alpha = roughness * roughness;
float D = PBR_D_GGX(NoH, alpha);
float V = PBR_V_SmithGGXCorrelated(NoV, NoL, alpha);
vec3  F = PBR_F_Schlick(F0, LoH);
return (D * V) * F * NoL;
}
#define SHADOW_SAMPLES 8
#define SHADOW_SPOT_RADIUS 0.25
#define SHADOW_OMNI_RADIUS 0.0625
const vec2 VOGEL_DISK[8] = vec2[8](
vec2(0.250000, 0.000000),
vec2(-0.319290, 0.292496),
vec2(0.048872, -0.556877),
vec2(0.402444, 0.524918),
vec2(-0.738535, -0.130636),
vec2(0.699605, -0.445031),
vec2(-0.234004, 0.870484),
vec2(-0.446271, -0.859268)
);
mat2 L_ShadowDebandingMatrix(vec2 fragCoord)
{
float r = M_TAU * M_HashIGN(fragCoord, uFrame.jitterIndex);
float sr = sin(r), cr = cos(r);
return mat2(vec2(cr, -sr), vec2(sr, cr));
}
vec4 L_ShadowProject(Shadow shadow, vec3 Pws)
{
vec4 P = vec4(Pws, 1.0);
return vec4(dot(shadow.viewProj[0], P), dot(shadow.viewProj[1], P), dot(shadow.viewProj[2], P), dot(shadow.viewProj[3], P));
}
float L_FilterShadow(Shadow shadow, vec4 tile, vec2 p, float depth, float radius, mat2 diskRot)
{
vec2 center = tile.xy + p * tile.z;
vec2 lo = tile.xy - shadow.tileExtent;
vec2 hi = tile.xy + shadow.tileExtent;
float visibility = 0.0;
for (int i = 0; i < SHADOW_SAMPLES; ++i)
{
vec2 uv = clamp(center + diskRot * VOGEL_DISK[i] * radius, lo, hi);
visibility += texture(uShadowTex, vec4(uv, tile.w, depth));
}
return visibility / float(SHADOW_SAMPLES);
}
float L_SampleShadowDir(Shadow shadow, float range, vec3 Pws, float Zvs, float NoL, mat2 diskRot)
{
vec3 p = L_ShadowProject(shadow, Pws).xyz;
float bias = shadow.depthBias + shadow.slopeBias * (1.0 - NoL);
float visibility = L_FilterShadow(shadow, L_GetShadowTile(shadow, 0), p.xy, p.z * 0.5 + 0.5 - bias, shadow.radius, diskRot);
float edgeFade = smoothstep(1.0, 0.9, max(abs(p.x), abs(p.y)));
float distFade = smoothstep(range, range * 0.75, Zvs);
return mix(1.0, visibility, edgeFade * distFade * shadow.opacity);
}
float L_SampleShadowSpot(Shadow shadow, vec3 P, mat2 diskRot)
{
vec4 p = L_ShadowProject(shadow, P);
vec4 tile = L_GetShadowTile(shadow, 0);
float radius = min(shadow.radius / p.w, SHADOW_SPOT_RADIUS * tile.z);
return L_FilterShadow(shadow, tile, p.xy / p.w, p.z / p.w * 0.5 + 0.5, radius, diskRot);
}
float L_SampleShadowOmni(Shadow shadow, vec3 lightToP, mat2 diskRot)
{
vec3 v = lightToP;
vec3 a = abs(v);
int face;
vec3 p;
if (a.x >= a.y && a.x >= a.z) face = (v.x > 0.0) ? 0 : 1, p = vec3((v.x > 0.0) ? -v.z : v.z, -v.y, a.x);
else if (a.y >= a.z) face = (v.y > 0.0) ? 2 : 3, p = vec3(v.x, (v.y > 0.0) ? v.z : -v.z, a.y);
else face = (v.z > 0.0) ? 4 : 5, p = vec3((v.z > 0.0) ? v.x : -v.x, -v.y, a.z);
vec4 tile = L_GetShadowTile(shadow, face);
float radius = min(shadow.radius / p.z, SHADOW_OMNI_RADIUS * tile.z);
return L_FilterShadow(shadow, tile, p.xy / p.z, shadow.depthProj.x / p.z + shadow.depthProj.y, radius, diskRot);
}
float L_SampleShadowLocal(int shadowTexel, vec3 lightPos, vec3 Pws, float NoL, mat2 diskRot)
{
Shadow shadow = L_GetShadow(shadowTexel);
float bias = shadow.depthBias + shadow.slopeBias * (1.0 - NoL);
vec3 P = Pws + normalize(lightPos - Pws) * bias;
float visibility = (shadow.type == LIGHT_SPOT)
? L_SampleShadowSpot(shadow, P, diskRot)
: L_SampleShadowOmni(shadow, P - lightPos, diskRot);
return mix(1.0, visibility, shadow.opacity);
}
float L_SampleShadowLocal(Light light, vec3 Pws, float NoL, mat2 diskRot)
{
return L_SampleShadowLocal(light.shadow, light.position, Pws, NoL, diskRot);
}
float L_Attenuation(Light light, vec3 L, float dist)
{
float atten = pow(1.0 - clamp(dist / light.range, 0.0, 1.0), light.falloff);
float cone = clamp(dot(L, -light.direction) * light.coneScale + light.coneOffset, 0.0, 1.0);
return atten * cone * cone * (3.0 - 2.0 * cone);
}
struct LightSurface {
vec3 P;
float depth;
vec3 N;
vec3 V;
float NoV;
vec3 F0;
float roughness;
};
void L_Brdf(LightSurface s, vec3 L, float NoL, vec3 radiance, float specular, out vec3 diff, out vec3 spec)
{
vec3 H = normalize(s.V + L);
float LoH = max(dot(L, H), 0.0);
float NoH = max(dot(s.N, H), 0.0);
diff = L_Diffuse(s.roughness, s.NoV, NoL, LoH) * radiance;
spec = L_Specular(s.F0, s.roughness, s.NoV, NoL, NoH, LoH) * radiance * specular;
}
bool L_ShadeDir(int index, LightSurface s, out vec3 diff, out vec3 spec, out float NoL)
{
vec3 L = -L_GetLightTexel(index, L_TEXEL_DIRECTION).xyz;
NoL = dot(s.N, L);
if (NoL <= 0.0) return false;
vec4 color = L_GetLightTexel(index, L_TEXEL_COLOR);
L_Brdf(s, L, NoL, color.rgb, color.w, diff, spec);
return true;
}
void L_ComputeDirect(LightSurface s, vec2 screenCoord, inout vec3 diff, inout vec3 spec)
{
mat2 diskRot = L_ShadowDebandingMatrix(gl_FragCoord.xy);
vec3 d, sp;
float NoL;
int dirEnd = uLightDir.x + uLightDir.y;
for (int i = 0; i < uLightDir.x; i++)
{
if (L_ShadeDir(i, s, d, sp, NoL))
{
diff += d;
spec += sp;
}
}
for (int i = uLightDir.x; i < dirEnd; i++)
{
if (L_ShadeDir(i, s, d, sp, NoL))
{
float range = L_GetLightTexel(i, L_TEXEL_POSITION).w;
int shadowTexel = int(L_GetLightTexel(i, L_TEXEL_CONE).w);
float shadow = L_SampleShadowDir(L_GetShadow(shadowTexel), range, s.P, s.depth, NoL, diskRot);
diff += d * shadow;
spec += sp * shadow;
}
}
ivec3 local = L_GetLocalLights(screenCoord, s.depth);
int shadowedBegin = local.x + local.y;
int localEnd = shadowedBegin + local.z;
for (int i = local.x; i < localEnd; i++)
{
int index = C_GetIndex(i);
vec4 position = L_GetLightTexel(index, L_TEXEL_POSITION);
vec3 Ldelta = position.xyz - s.P;
float Ldist = length(Ldelta);
if (Ldist >= position.w) continue;
vec3 L = Ldelta / max(Ldist, 1e-4);
NoL = dot(s.N, L);
vec4 direction = L_GetLightTexel(index, L_TEXEL_DIRECTION);
vec4 cone = L_GetLightTexel(index, L_TEXEL_CONE);
float c = clamp(dot(L, -direction.xyz) * cone.x + cone.y, 0.0, 1.0);
if (NoL <= 0.0 || c <= 0.0) continue;
float atten = pow(1.0 - clamp(Ldist / position.w, 0.0, 1.0), direction.w) * c * c * (3.0 - 2.0 * c);
vec4 color = L_GetLightTexel(index, L_TEXEL_COLOR);
L_Brdf(s, L, NoL, color.rgb * atten, color.w, d, sp);
if (i >= shadowedBegin && atten > 1e-4)
{
float shadow = L_SampleShadowLocal(int(cone.w), position.xyz, s.P, NoL, diskRot);
d *= shadow;
sp *= shadow;
}
diff += d;
spec += sp;
}
}
#define V_PROJ_PERSP 0
#define V_PROJ_ORTHO 1
struct View {
vec3 position;
mat4 view;
mat4 invView;
mat4 proj;
mat4 invProj;
mat4 viewProj;
int projMode;
float aspect;
float near;
float far;
};
layout(std140) uniform ViewBlock {
View uView;
};
vec3 V_GetViewPosition(vec2 texCoord, float linearDepth)
{
vec2 ndc = texCoord * 2.0 - 1.0;
if (uView.projMode == V_PROJ_ORTHO)
{
vec2 xyScale = vec2(1.0 / uView.proj[0][0], 1.0 / uView.proj[1][1]);
return vec3(ndc * xyScale, -linearDepth);
}
float tanHalfFov = 1.0 / uView.proj[1][1];
vec3 viewRay = vec3(ndc.x * tanHalfFov * uView.aspect, ndc.y * tanHalfFov, -1.0);
return viewRay * linearDepth;
}
vec3 V_GetViewPosition(sampler2D texLinearDepth, vec2 screenCoord)
{
float linearDepth = textureLod(texLinearDepth, F_TexCoordClamped(texLinearDepth, screenCoord), 0.0).r;
return V_GetViewPosition(screenCoord, linearDepth);
}
vec3 V_GetViewPosition(sampler2D texLinearDepth, ivec2 pixCoord)
{
vec2 texCoord = (vec2(pixCoord) + 0.5) / F_RegionSize(texLinearDepth);
float linearDepth = texelFetch(texLinearDepth, pixCoord, 0).r;
return V_GetViewPosition(texCoord, linearDepth);
}
vec3 V_GetWorldPosition(vec3 viewPosition)
{
return (uView.invView * vec4(viewPosition, 1.0)).xyz;
}
vec3 V_GetWorldPosition(vec2 texCoord, float linearDepth)
{
vec3 viewPosition = V_GetViewPosition(texCoord, linearDepth);
return V_GetWorldPosition(viewPosition);
}
vec3 V_GetWorldPosition(sampler2D texLinearDepth, vec2 screenCoord)
{
float linearDepth = textureLod(texLinearDepth, F_TexCoordClamped(texLinearDepth, screenCoord), 0.0).r;
return V_GetWorldPosition(screenCoord, linearDepth);
}
vec3 V_GetWorldPosition(sampler2D texLinearDepth, ivec2 pixCoord)
{
vec2 texCoord = (vec2(pixCoord) + 0.5) / F_RegionSize(texLinearDepth);
float linearDepth = texelFetch(texLinearDepth, pixCoord, 0).r;
return V_GetWorldPosition(texCoord, linearDepth);
}
vec3 V_GetViewNormal(vec3 worldNormal)
{
return normalize(mat3(uView.view) * worldNormal);
}
vec3 V_GetViewNormal(vec2 encWorldNormal)
{
vec3 worldNormal = M_DecodeOctahedral(encWorldNormal);
return V_GetViewNormal(worldNormal);
}
vec3 V_GetViewNormal(sampler2D texNormal, vec2 screenCoord)
{
vec2 encWorldNormal = textureLod(texNormal, F_TexCoordClamped(texNormal, screenCoord), 0.0).rg;
return V_GetViewNormal(encWorldNormal);
}
vec3 V_GetViewNormal(sampler2D texNormal, ivec2 pixCoord)
{
vec2 encWorldNormal = texelFetch(texNormal, pixCoord, 0).rg;
return V_GetViewNormal(encWorldNormal);
}
vec3 V_GetWorldNormal(sampler2D texNormal, vec2 screenCoord)
{
vec2 encWorldNormal = textureLod(texNormal, F_TexCoordClamped(texNormal, screenCoord), 0.0).rg;
return M_DecodeOctahedral(encWorldNormal);
}
vec3 V_GetWorldNormal(sampler2D texNormal, ivec2 pixCoord)
{
vec2 encWorldNormal = texelFetch(texNormal, pixCoord, 0).rg;
return M_DecodeOctahedral(encWorldNormal);
}
vec2 V_GetDepthGradient(vec2 texCoord, float linearDepth, vec3 viewNormal)
{
const float EPS = 1e-3;
vec3 P = V_GetViewPosition(texCoord, linearDepth);
vec2 gradient;
for (int i = 0; i < 2; i++)
{
vec2 uv = texCoord;
uv[i] += EPS;
vec3 origin = V_GetViewPosition(uv, 0.0);
vec3 dir = V_GetViewPosition(uv, 1.0) - origin;
float NoD = dot(viewNormal, dir);
NoD = (NoD < 0.0 ? -1.0 : 1.0) * max(abs(NoD), 1e-3);
float t = dot(viewNormal, P - origin) / NoD;
gradient[i] = (t - linearDepth) / EPS;
}
return clamp(gradient, vec2(-4.0 * linearDepth), vec2(4.0 * linearDepth));
}
vec2 V_ViewToScreen(vec3 viewPosition)
{
vec4 clipPos = uView.proj * vec4(viewPosition, 1.0);
return (clipPos.xy / clipPos.w) * 0.5 + 0.5;
}
void main()
{
ivec2 pixCoord = ivec2(gl_FragCoord.xy);
float depth = texelFetch(uDepthTex, pixCoord, 0).r;
vec3 albedo = texelFetch(uAlbedoTex, pixCoord, 0).rgb;
vec4 orm = texelFetch(uOrmTex, pixCoord, 0);
LightSurface surface;
surface.P = V_GetWorldPosition(vTexCoord, depth);
surface.depth = depth;
surface.N = V_GetWorldNormal(uNormalTex, pixCoord);
surface.V = normalize(uView.position - surface.P);
surface.NoV = max(dot(surface.N, surface.V), 1e-4);
surface.F0 = PBR_F0(orm.b, orm.w, albedo);
surface.roughness = orm.g;
vec3 diff = vec3(0.0);
vec3 spec = vec3(0.0);
L_ComputeDirect(surface, vTexCoord, diff, spec);
FragRadiance = vec4(diff * albedo * (1.0 - orm.b), 1.0);
FragSpecular = vec4(spec, 1.0);
}
