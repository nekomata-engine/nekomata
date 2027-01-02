#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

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
out vec4 FragColor;
uniform sampler2D uSceneTex;
vec3 TonemapReinhard(vec3 color, float pWhite)
{
float whiteSquared = pWhite * pWhite;
vec3 whiteSquaredColor = whiteSquared * color;
return (whiteSquaredColor + color * color) / (whiteSquaredColor + whiteSquared);
}
vec3 TonemapFilmic(vec3 color, float pWhite)
{
const float exposureBias = 2.0;
const float A = 0.22 * exposureBias * exposureBias;
const float B = 0.30 * exposureBias;
const float C = 0.10;
const float D = 0.20;
const float E = 0.01;
const float F = 0.30;
vec3 colorTonemapped = ((color * (A * color + C * B) + D * E) / (color * (A * color + B) + D * F)) - E / F;
float pWhiteTonemapped = ((pWhite * (A * pWhite + C * B) + D * E) / (pWhite * (A * pWhite + B) + D * F)) - E / F;
return colorTonemapped / pWhiteTonemapped;
}
vec3 TonemapACES(vec3 color, float pWhite)
{
const float exposureBias = 1.8;
const float A = 0.0245786;
const float B = 0.000090537;
const float C = 0.983729;
const float D = 0.432951;
const float E = 0.238081;
const mat3 rgb_to_rrt = mat3(
vec3(0.59719 * exposureBias, 0.35458 * exposureBias, 0.04823 * exposureBias),
vec3(0.07600 * exposureBias, 0.90834 * exposureBias, 0.01566 * exposureBias),
vec3(0.02840 * exposureBias, 0.13383 * exposureBias, 0.83777 * exposureBias)
);
const mat3 odt_to_rgb = mat3(
vec3(1.60475, -0.53108, -0.07367),
vec3(-0.10208, 1.10813, -0.00605),
vec3(-0.00327, -0.07276, 1.07602)
);
color *= rgb_to_rrt;
vec3 colorTonemapped = (color * (color + A) - B) / (color * (C * color + D) + E);
colorTonemapped *= odt_to_rgb;
pWhite *= exposureBias;
float pWhiteTonemapped = (pWhite * (pWhite + A) - B) / (pWhite * (C * pWhite + D) + E);
return colorTonemapped / pWhiteTonemapped;
}
vec3 AgXContrastApprox(vec3 x)
{
vec3 x2 = x * x;
vec3 x4 = x2 * x2;
return 0.021 * x + 4.0111 * x2 - 25.682 * x2 * x + 70.359 * x4 - 74.778 * x4 * x + 27.069 * x4 * x2;
}
vec3 TonemapAgX(vec3 color)
{
const mat3 srgbToRec2020AgxInsetMat = mat3(
0.54490813676363087053, 0.14044005884001287035, 0.088827411851915368603,
0.37377945959812267119, 0.75410959864013760045, 0.17887712465043811023,
0.081384976686407536266, 0.10543358536857773485, 0.73224999956948382528
);
const mat3 agxOutsetRec2020ToSrgbMatrix = mat3(
1.9645509602733325934, -0.29932243390911083839, -0.16436833806080403409,
-0.85585845117807513559, 1.3264510741502356555, -0.23822464068860595117,
-0.10886710826831608324, -0.027084020983874825605, 1.402665347143271889
);
const float minEV = -12.4739311883324;
const float maxEV = 4.02606881166759;
color = max(color, 2e-10);
color = srgbToRec2020AgxInsetMat * color;
color = clamp(log2(color), minEV, maxEV);
color = (color - minEV) / (maxEV - minEV);
color = AgXContrastApprox(color);
color = pow(color, vec3(2.4));
color = agxOutsetRec2020ToSrgbMatrix * color;
return color;
}
vec3 Tonemapping(vec3 color, float exposure, float pWhite)
{
color *= exposure;
switch (uTonemap.mode)
{
case TONEMAP_REINHARD:
color = TonemapReinhard(max(vec3(0.0), color), pWhite);
break;
case TONEMAP_FILMIC:
color = TonemapFilmic(max(vec3(0.0), color), pWhite);
break;
case TONEMAP_ACES:
color = TonemapACES(max(vec3(0.0), color), pWhite);
break;
case TONEMAP_AGX:
color = TonemapAgX(color);
break;
default:
break;
}
return color;
}
vec3 Adjustments(vec3 color, float brightness, float contrast, float saturation)
{
color = mix(vec3(0.0), color, brightness);
color = mix(vec3(0.5), color, contrast);
color = mix(vec3(dot(vec3(1.0), color) * 0.33333), color, saturation);
return color;
}
vec3 Debanding(vec3 color)
{
const float ditherStrength = 1.0 / 255.0;
float n = M_HashIGN(gl_FragCoord.xy);
float d = (n - 0.5) * ditherStrength;
return color + d;
}
void main()
{
vec4 color = texelFetch(uSceneTex, ivec2(gl_FragCoord.xy), 0);
color.rgb = Tonemapping(color.rgb, uTonemap.exposure, uTonemap.white);
color.rgb = Adjustments(color.rgb, uBcs.brightness, uBcs.contrast, uBcs.saturation);
color.rgb = C_LinearToSrgb(color.rgb);
FragColor = vec4(Debanding(color.rgb), color.a);
}
