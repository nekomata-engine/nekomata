#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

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
struct S_UpsampleWeights {
ivec2 center;
ivec2 maxCoord;
float w[9];
};
#define S_UPSAMPLE_RING_WEIGHT 0.02
#define S_UPSAMPLE_NORMAL_POWER 8.0
struct S_UpsampleSetup {
vec2 f;
vec2 texelGradient;
float planeBias;
float invTolerance;
};
S_UpsampleSetup S_SetupUpsample(vec2 depthRes, vec2 screenCoord, float refDepth, vec2 depthGradient, float tolerance, out S_UpsampleWeights r)
{
vec2 pixLow = screenCoord * depthRes - 0.5;
vec2 center = floor(pixLow + 0.5);
S_UpsampleSetup su;
su.f = pixLow - center;
su.texelGradient = depthGradient / depthRes;
su.planeBias = 0.25 * (abs(su.texelGradient.x) + abs(su.texelGradient.y));
su.invTolerance = 1.0 / (max(refDepth * tolerance, 1e-4) + su.planeBias);
r.center = ivec2(center);
r.maxCoord = ivec2(depthRes) - 1;
return su;
}
ivec2 S_UpsampleTap(S_UpsampleWeights r, int i)
{
return clamp(r.center + ivec2(i % 3, i / 3) - 1, ivec2(0), r.maxCoord);
}
float S_UpsampleTapWeight(S_UpsampleSetup su, int i, float refDepth, float depth)
{
vec2 delta = vec2(ivec2(i % 3, i / 3) - 1) - su.f;
vec2 axis = max(1.0 - abs(delta), 0.0) + S_UPSAMPLE_RING_WEIGHT;
float expected = refDepth + dot(su.texelGradient, delta) - su.planeBias;
float x = (depth - expected) * su.invTolerance;
float denom = 1.0 + x * x;
return axis.x * axis.y / (denom * denom);
}
void S_NormalizeUpsample(inout S_UpsampleWeights r, float wSum)
{
float invWSum = 1.0 / max(wSum, 1e-30);
for (int i = 0; i < 9; i++)
{
r.w[i] *= invWSum;
}
}
S_UpsampleWeights S_ComputeUpsampleWeights(sampler2D depthHalfTex, vec2 screenCoord, float refDepth, vec2 depthGradient, float tolerance)
{
S_UpsampleWeights r;
S_UpsampleSetup su = S_SetupUpsample(F_RegionSize(depthHalfTex), screenCoord, refDepth, depthGradient, tolerance, r);
float wSum = 0.0;
for (int i = 0; i < 9; i++)
{
float depth = texelFetch(depthHalfTex, S_UpsampleTap(r, i), 0).r;
r.w[i] = S_UpsampleTapWeight(su, i, refDepth, depth);
wSum += r.w[i];
}
S_NormalizeUpsample(r, wSum);
return r;
}
S_UpsampleWeights S_ComputeUpsampleWeights(sampler2D depthHalfTex, sampler2D normalHalfTex, vec2 screenCoord, float refDepth, vec3 refNormal, vec2 depthGradient, float tolerance)
{
S_UpsampleWeights r;
S_UpsampleSetup su = S_SetupUpsample(F_RegionSize(depthHalfTex), screenCoord, refDepth, depthGradient, tolerance, r);
float wSum = 0.0;
for (int i = 0; i < 9; i++)
{
ivec2 p = S_UpsampleTap(r, i);
float depth = texelFetch(depthHalfTex, p, 0).r;
vec3 normal = M_DecodeOctahedral(texelFetch(normalHalfTex, p, 0).rg);
float facing = pow(0.5 + 0.5 * dot(normal, refNormal), S_UPSAMPLE_NORMAL_POWER) + 1e-4;
r.w[i] = S_UpsampleTapWeight(su, i, refDepth, depth) * facing;
wSum += r.w[i];
}
S_NormalizeUpsample(r, wSum);
return r;
}
vec4 S_Upsample(sampler2D source, S_UpsampleWeights uw)
{
vec4 result = vec4(0.0);
for (int i = 0; i < 9; i++)
{
result += texelFetch(source, S_UpsampleTap(uw, i), 0) * uw.w[i];
}
return result;
}
vec4 S_Upsample(sampler2D source, sampler2D depthHalfTex, vec2 screenCoord, float refDepth, vec2 depthGradient, float tolerance)
{
S_UpsampleWeights uw = S_ComputeUpsampleWeights(depthHalfTex, screenCoord, refDepth, depthGradient, tolerance);
return S_Upsample(source, uw);
}
vec3 C_LinearToSrgb(vec3 color)
{
return max(vec3(1.055) * pow(color, vec3(0.416666667)) - vec3(0.055), vec3(0.0));
}
vec4 C_LinearToSrgb(vec4 color)
{
return vec4(C_LinearToSrgb(color.rgb), color.a);
}
vec3 C_SrgbToLinear(vec3 color)
{
return color * (color * (color * 0.305306011 + 0.682171111) + 0.012522878);
}
vec4 C_SrgbToLinear(vec4 color)
{
return vec4(C_SrgbToLinear(color.rgb), color.a);
}
float C_Luminance(vec3 color)
{
return dot(color, vec3(0.2126, 0.7152, 0.0722));
}
float C_Luminance(vec4 color)
{
return C_Luminance(color.rgb);
}
vec3 C_Tonemap(vec3 color)
{
return color / (1.0 + max(max(color.r, color.g), color.b));
}
vec4 C_Tonemap(vec4 color)
{
return vec4(C_Tonemap(color.rgb), color.a);
}
vec3 C_UnTonemap(vec3 color)
{
return color / max(1.0 - max(max(color.r, color.g), color.b), 1e-4);
}
vec4 C_UnTonemap(vec4 color)
{
return vec4(C_UnTonemap(color.rgb), color.a);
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
#define FOG_DISABLED        0
#define FOG_LINEAR          1
#define FOG_EXP2            2
#define FOG_EXP             3
#define BLOOM_MIX           1
#define BLOOM_ADDITIVE      2
#define BLOOM_SCREEN        3
#define TONEMAP_LINEAR      0
#define TONEMAP_REINHARD    1
#define TONEMAP_FILMIC      2
#define TONEMAP_ACES        3
#define TONEMAP_AGX         4
struct E_Ambient {
vec4 rotation;
vec4 color;
float energy;
int irradiance;
int prefilter;
};
struct E_Ssao {
int sliceCount;
int stepCount;
float radius;
float thinCompensation;
float intensity;
float power;
bool enabled;
};
struct E_Ssgi {
int sliceCount;
float edgeFade;
float distanceFalloff;
float normalRejection;
float intensity;
float aoIntensity;
float aoPower;
bool enabled;
};
struct E_Ssr {
int maxLevel;
int maxIterations;
float thickness;
float edgeFade;
bool enabled;
};
struct E_Fog {
vec4 color;
float start;
float end;
float density;
float skyAffect;
int mode;
};
struct E_VFog {
vec4 scatteringColor;
vec4 emissionColor;
float scatteringDensity;
float absorptionDensity;
float anisotropy;
float emissionEnergy;
float skyAffect;
float dist;
float stepSize;
bool enabled;
};
struct E_Dof {
float focusPoint;
float focusScale;
float nearScale;
float maxBlurSize;
int mode;
};
struct E_Bloom {
vec4 prefilter;
float intensity;
int mode;
};
struct E_Tonemap {
float exposure;
float white;
int mode;
};
struct E_Bcs {
float brightness;
float contrast;
float saturation;
};
layout(std140) uniform EnvBlock {
E_Ambient uAmbient;
E_Ssao uSsao;
E_Ssgi uSsgi;
E_Ssr uSsr;
E_Fog uFog;
E_VFog uVFog;
E_Dof uDof;
E_Bloom uBloom;
E_Tonemap uTonemap;
E_Bcs uBcs;
};
in vec2 vTexCoord;
layout(location = 0) out vec4 FragRadiance;
layout(location = 1) out vec4 FragSpecular;
uniform sampler2D uAlbedoTex;
uniform sampler2D uNormalTex;
uniform sampler2D uGeomNormalTex;
uniform sampler2D uDepthTex;
uniform sampler2D uDepthHalfTex;
uniform sampler2D uNormalHalfTex;
uniform sampler2D uSsaoTex;
uniform sampler2D uSsgiTex;
uniform sampler2D uOrmTex;
uniform sampler2D uIrradianceTex;
uniform samplerCube uPrefilterTex;
uniform sampler2D uBrdfLutTex;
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
#define P_TEXELS            5
layout(std140) uniform ProbeBlock {
ivec4 uProbeGrid;
ivec2 uProbeList;
vec2 uProbeSlice;
int uProbeTable;
int uProbeData;
int uNumPrefilterLevels;
bool uUseProbeEnergy;
bool uUseAmbientMap;
};
struct Probe {
vec4 invRotation;
vec3 center;
float blend;
vec3 halfSize;
float energy;
vec3 capturePosition;
bool boxProjection;
int irradiance;
int prefilter;
};
Probe P_GetProbe(int index)
{
int texel = uProbeData + index * P_TEXELS;
vec4 center = texelFetch(uClusterDataTex, ivec2((texel + 1) % 1024, (texel + 1) / 1024), 0);
vec4 halfSize = texelFetch(uClusterDataTex, ivec2((texel + 2) % 1024, (texel + 2) / 1024), 0);
vec4 capture = texelFetch(uClusterDataTex, ivec2((texel + 3) % 1024, (texel + 3) / 1024), 0);
vec4 maps = texelFetch(uClusterDataTex, ivec2((texel + 4) % 1024, (texel + 4) / 1024), 0);
Probe probe;
probe.invRotation = texelFetch(uClusterDataTex, ivec2((texel + 0) % 1024, (texel + 0) / 1024), 0);
probe.center = center.xyz;
probe.blend = center.w;
probe.halfSize = halfSize.xyz;
probe.energy = uUseProbeEnergy ? halfSize.w : 1.0;
probe.capturePosition = capture.xyz;
probe.boxProjection = (capture.w != 0.0);
probe.irradiance = int(maps.x);
probe.prefilter = int(maps.y);
return probe;
}
ivec2 P_GetProbes(vec2 screenCoord, float linearDepth)
{
if (uProbeGrid.x == 0) return uProbeList;
int slice = C_GetSlice(uProbeGrid, uProbeSlice, linearDepth);
if (slice < 0 || slice >= uProbeGrid.z) return ivec2(0);
ivec2 xy = C_GetTile(uProbeGrid, screenCoord);
int cluster = xy.x + uProbeGrid.x * (xy.y + uProbeGrid.y * slice);
return ivec2(texelFetch(uClusterTableTex, ivec2((uProbeTable + cluster) % 1024, (uProbeTable + cluster) / 1024), 0).rg);
}
float IBL_GetSpecularOcclusion(float NoV, float ao, float roughness)
{
return clamp(pow(NoV + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao, 0.0, 1.0);
}
vec3 IBL_SampleIrradiance(sampler2D irradiance, int row, vec3 N)
{
vec4 a[3], b[3];
for (int i = 0; i < 3; i++)
{
a[i] = texelFetch(irradiance, ivec2(i, row), 0);
b[i] = texelFetch(irradiance, ivec2(i + 3, row), 0);
}
vec3 c = texelFetch(irradiance, ivec2(6, row), 0).rgb;
vec4 n1 = vec4(N, 1.0);
vec4 n2 = vec4(N.xy * N.yz, N.z * N.z, N.z * N.x);
vec3 result = vec3(dot(a[0], n1), dot(a[1], n1), dot(a[2], n1));
result += vec3(dot(b[0], n2), dot(b[1], n2), dot(b[2], n2));
result += c * (N.x * N.x - N.y * N.y);
vec3 D = a[0].xyz * 0.2126 + a[1].xyz * 0.7152 + a[2].xyz * 0.0722;
D /= max(length(D), 1e-8);
vec4 d2 = vec4(D.xy * D.yz, D.z * D.z - 1.0 / 3.0, D.z * D.x);
vec3 l1 = vec3(dot(a[0].xyz, D), dot(a[1].xyz, D), dot(a[2].xyz, D));
vec3 l2 = vec3(dot(b[0], d2), dot(b[1], d2), dot(b[2], d2)) + c * (D.x * D.x - D.y * D.y);
vec3 intensity = 0.8 * max(min(2.0 * l1, 3.2 * l2), 0.0);
float NoD = dot(N, D);
result += intensity * (max(NoD, 0.0) - ((0.46875 * NoD + 0.5) * NoD + 0.09375));
return max(result, 0.0);
}
vec3 IBL_SamplePrefilter(samplerCube prefilter, int index, vec3 R, float roughness, int numLevels)
{
float mipLevel = roughness * float(numLevels - 1);
return textureLod(prefilter, R, mipLevel).rgb;
}
void IBL_MultiScattering(inout vec3 diff, inout vec3 spec, vec3 diffuse, vec3 F0, vec2 brdf, float NoV)
{
vec3 FssEss = F0 * brdf.x + brdf.y;
float Ess = brdf.x + brdf.y;
float Ems = 1.0 - Ess;
vec3 Favg = F0 + (1.0 - F0) / 21.0;
vec3 FmsD = max(1.0 - (1.0 - Ess) * Favg, vec3(1e-6));
vec3 Fms = FssEss * Favg / FmsD;
vec3 kD = diffuse * (1.0 - FssEss);
diff *= (Fms * Ems + kD);
spec *= FssEss;
}
float ProbeWeight(Probe probe, vec3 localP)
{
vec3 outside = max(abs(localP) - probe.halfSize, 0.0);
return clamp(1.0 - length(outside) / probe.blend, 0.0, 1.0);
}
vec3 ProbeBoxProjection(Probe probe, vec3 P, vec3 localP, vec3 R)
{
vec3 localR = M_QuatRotate(probe.invRotation, R);
vec3 side = mix(vec3(-1.0), vec3(1.0), greaterThanEqual(localR, vec3(0.0)));
vec3 t = max(probe.halfSize - localP * side, 0.0) / max(abs(localR), 1e-6);
return P + R * min(t.x, min(t.y, t.z)) - probe.capturePosition;
}
void ComputeAmbient(inout vec3 outDiff, inout vec3 outSpec, vec3 kD, vec3 orm, vec3 F0, vec3 P, vec3 N, vec3 V, float NoV, vec2 screenCoord, float linearDepth)
{
float occlusion = orm.x;
float roughness = orm.y;
vec3 R = reflect(-V, N);
vec3 diff = vec3(0.0);
vec3 spec = vec3(0.0);
float diffLeft = 1.0;
float specLeft = 1.0;
ivec2 probes = P_GetProbes(screenCoord, linearDepth);
for (int i = 0; i < probes.y && max(diffLeft, specLeft) > 1e-3; i++)
{
Probe probe = P_GetProbe(C_GetIndex(probes.x + i));
vec3 localP = M_QuatRotate(probe.invRotation, P - probe.center);
float weight = ProbeWeight(probe, localP);
if (weight <= 0.0) continue;
if (probe.irradiance >= 0)
{
diff += diffLeft * weight * probe.energy * IBL_SampleIrradiance(uIrradianceTex, probe.irradiance, N);
diffLeft *= 1.0 - weight;
}
if (probe.prefilter >= 0)
{
vec3 dir = probe.boxProjection ? ProbeBoxProjection(probe, P, localP, R) : R;
spec += specLeft * weight * probe.energy * IBL_SamplePrefilter(uPrefilterTex, probe.prefilter, dir, roughness, uNumPrefilterLevels);
specLeft *= 1.0 - weight;
}
}
if (diffLeft > 0.0)
{
vec3 ambient = uAmbient.color.rgb;
if (uUseAmbientMap && uAmbient.irradiance >= 0) ambient = IBL_SampleIrradiance(uIrradianceTex, uAmbient.irradiance, M_QuatRotate(uAmbient.rotation, N));
diff += diffLeft * uAmbient.energy * ambient;
}
if (specLeft > 0.0 && uUseAmbientMap && uAmbient.prefilter >= 0)
{
spec += specLeft * IBL_SamplePrefilter(uPrefilterTex, uAmbient.prefilter, M_QuatRotate(uAmbient.rotation, R), roughness, uNumPrefilterLevels);
}
diff *= occlusion;
spec *= IBL_GetSpecularOcclusion(NoV, occlusion, roughness);
vec2 brdf = texture(uBrdfLutTex, vec2(NoV, roughness)).xy;
IBL_MultiScattering(diff, spec, kD, F0, brdf, NoV);
outDiff += diff;
outSpec += spec;
}
float GTAO_MultiBounce(float visibility, vec3 albedo)
{
float a = dot(albedo, vec3(1.0 / 3.0));
float x = visibility;
float b0 =  2.0404 * a - 0.3324;
float b1 = -4.7951 * a + 0.6417;
float b2 =  2.7552 * a + 0.6903;
return max(x, ((x * b0 + b1) * x + b2) * x);
}
void main()
{
ivec2 pixCoord = ivec2(gl_FragCoord.xy);
vec3 albedo = texelFetch(uAlbedoTex, pixCoord, 0).rgb;
float depth = texelFetch(uDepthTex, pixCoord, 0).r;
vec4 orm = texelFetch(uOrmTex, pixCoord, 0);
vec3 P = V_GetWorldPosition(vTexCoord, depth);
vec3 N = V_GetWorldNormal(uNormalTex, pixCoord);
vec3 V = normalize(uView.position - P);
float NoV = max(dot(N, V), 0.0);
vec3 F0 = PBR_F0(orm.z, orm.w, albedo);
vec3 kD = albedo * (1.0 - orm.z);
vec3 indirect = vec3(0.0);
if (uSsao.enabled || uSsgi.enabled)
{
vec3 geomN = V_GetViewNormal(uGeomNormalTex, pixCoord);
vec2 depthGradient = V_GetDepthGradient(vTexCoord, depth, geomN);
S_UpsampleWeights uw = S_ComputeUpsampleWeights(uDepthHalfTex, uNormalHalfTex, vTexCoord, depth, N, depthGradient, 0.01);
float visibility = 1.0;
if (uSsgi.enabled)
{
vec4 gi = S_Upsample(uSsgiTex, uw);
visibility = pow(clamp(1.0 - (1.0 - gi.a) * uSsgi.aoIntensity, 0.0, 1.0), uSsgi.aoPower);
indirect = C_UnTonemap(gi.rgb) * uSsgi.intensity * kD;
}
if (uSsao.enabled)
{
float ao = S_Upsample(uSsaoTex, uw).r;
ao = clamp(1.0 - (1.0 - ao) * uSsao.intensity, 0.0, 1.0);
visibility = min(visibility, ao);
}
orm.x *= GTAO_MultiBounce(visibility, albedo);
}
vec3 diff = vec3(0.0);
vec3 spec = vec3(0.0);
ComputeAmbient(diff, spec, kD, orm.rgb, F0, P, N, V, NoV, vTexCoord, depth);
FragRadiance = vec4(diff + indirect, 1.0);
FragSpecular = vec4(spec, 1.0);
}
