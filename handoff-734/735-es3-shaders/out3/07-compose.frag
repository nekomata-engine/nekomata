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
layout(location = 0) out vec4 FragColor;
uniform sampler2D uAlbedoTex;
uniform sampler2D uRadianceTex;
uniform sampler2D uSpecularTex;
uniform sampler2D uOrmTex;
uniform sampler2D uSsrTex;
uniform float uSsrNumLevels;
void main()
{
vec3 albedo = texelFetch(uAlbedoTex, ivec2(gl_FragCoord.xy), 0).rgb;
vec3 radiance = texelFetch(uRadianceTex, ivec2(gl_FragCoord.xy), 0).rgb;
vec3 specular = texelFetch(uSpecularTex, ivec2(gl_FragCoord.xy), 0).rgb;
vec4 orm = texelFetch(uOrmTex, ivec2(gl_FragCoord).xy, 0);
vec4 ssr = C_UnTonemap(textureLod(uSsrTex, F_TexCoordClamped(uSsrTex, vTexCoord), orm.y * uSsrNumLevels));
vec3 F0 = PBR_F0(orm.z, orm.w, albedo);
vec3 kS_approx = F0 * (1.0 - orm.y * 0.5);
specular = mix(specular, kS_approx * ssr.rgb, ssr.a);
FragColor = vec4(radiance + specular, 1.0);
}
