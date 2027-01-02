#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

#define EPSILON 1e-6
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
in vec3 vPosition;
out vec4 FragColor;
uniform samplerCube uSourceTex;
uniform float uSourceNumLevels;
uniform float uSourceFaceSize;
uniform float uRoughness;
uniform int uSampleCount;
float DistributionGGX(vec3 N, vec3 H, float a2)
{
float NoH = max(dot(N, H), 0.0);
float NoH2 = NoH * NoH;
float nom = a2;
float denom = (NoH2 * (a2 - 1.0) + 1.0);
denom = M_PI * denom * denom;
return nom / max(denom, EPSILON);
}
vec3 ImportanceSampleGGX(vec2 Xi, float a, mat3 OBN)
{
float phi = M_TAU * Xi.x;
float cosTheta = sqrt((1.0 - Xi.y) / (1.0 + (a * a - 1.0) * Xi.y));
float sinTheta = sqrt(max(1.0 - cosTheta * cosTheta, 0.0));
vec3 H;
H.x = cos(phi) * sinTheta;
H.y = sin(phi) * sinTheta;
H.z = cosTheta;
return normalize(OBN * H);
}
float ComputeMipLevel(float pdf, float cubeResolution)
{
float saTexel = 4.0 * M_PI / (6.0 * cubeResolution * cubeResolution);
float saSample = 1.0 / (float(uSampleCount) * max(pdf, EPSILON));
return max(0.0, 0.5 * log2(saSample / saTexel));
}
void main()
{
vec3 N = normalize(vPosition);
vec3 V = N;
if (uRoughness <= EPSILON)
{
FragColor = textureLod(uSourceTex, N, 0.0);
return;
}
float a = uRoughness * uRoughness;
float a2 = a * a;
mat3 OBN = M_OrthonormalBasis(N);
vec3 prefilteredColor = vec3(0.0);
float totalWeight = 0.0;
for (uint i = 0u; i < uint(uSampleCount); ++i)
{
vec2 Xi = M_Hammersley(i, uint(uSampleCount));
vec3 H = ImportanceSampleGGX(Xi, a, OBN);
vec3 L = normalize(reflect(-V, H));
float NoL = max(dot(N, L), 0.0);
if (NoL > EPSILON)
{
float D = DistributionGGX(N, H, a2);
float NoH = max(dot(N, H), 0.0);
float HdotV = max(dot(H, V), 0.0);
float pdf = (D * NoH) / max(4.0 * HdotV, EPSILON);
float mipLevel = ComputeMipLevel(pdf, uSourceFaceSize);
mipLevel = clamp(mipLevel, 0.0, uSourceNumLevels - 1.0);
vec3 sampleColor = textureLod(uSourceTex, L, mipLevel).rgb;
prefilteredColor += sampleColor * NoL;
totalWeight += NoL;
}
}
prefilteredColor = prefilteredColor / max(totalWeight, EPSILON);
FragColor = vec4(prefilteredColor, 1.0);
}
