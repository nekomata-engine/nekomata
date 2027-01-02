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
in vec3 vPosition;
out vec4 FragColor;
uniform vec3 uSkyTopColor;
uniform vec3 uSkyHorizonColor;
uniform float uSkyHorizonCurve;
uniform float uSkyEnergy;
uniform vec3 uGroundBottomColor;
uniform vec3 uGroundHorizonColor;
uniform float uGroundHorizonCurve;
uniform float uGroundEnergy;
uniform vec3 uSunDirection;
uniform vec3 uSunColor;
uniform float uSunSize;
uniform float uSunCurve;
uniform float uSunEnergy;
void main()
{
vec3 eyeDir = normalize(vPosition);
vec3 sunDir = normalize(uSunDirection);
float verticalAngle = acos(clamp(eyeDir.y, -1.0, 1.0));
vec3 color;
if (eyeDir.y >= 0.0)
{
float c = (1.0 - verticalAngle / (M_PI * 0.5));
float skyGradient = clamp(1.0 - pow(1.0 - c, 1.0 / max(uSkyHorizonCurve, 0.001)), 0.0, 1.0);
color = mix(uSkyHorizonColor, uSkyTopColor, skyGradient) * uSkyEnergy;
}
else
{
float c = (verticalAngle - (M_PI * 0.5)) / (M_PI * 0.5);
float groundGradient = clamp(1.0 - pow(1.0 - c, 1.0 / max(uGroundHorizonCurve, 0.001)), 0.0, 1.0);
color = mix(uGroundHorizonColor, uGroundBottomColor, groundGradient) * uGroundEnergy;
}
float sunAngle = acos(dot(sunDir, eyeDir));
if (sunAngle < uSunSize)
{
color = uSunColor * uSunEnergy;
}
else if (sunAngle < uSunSize * 10.0)
{
float c2 = (sunAngle - uSunSize) / (uSunSize * 10.0 - uSunSize);
float sunFade = clamp(1.0 - pow(1.0 - c2, 1.0 / max(uSunCurve, 0.001)), 0.0, 1.0);
color = mix(uSunColor * uSunEnergy, color, sunFade);
}
FragColor = vec4(color, 1.0);
}
