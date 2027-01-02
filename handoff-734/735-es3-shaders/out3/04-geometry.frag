#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

#define STAGE_FRAG
#define GEOMETRY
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
#if defined(MOTION)
struct Temporal {
mat4 viewProj;
mat4 prevViewProj;
mat4 invViewProj;
vec2 jitter;
};
layout(std140) uniform TemporalBlock {
Temporal uTemporal;
};
vec2 T_Velocity(vec4 clip, vec4 prevClip)
{
return (clip.xy / clip.w - prevClip.xy / prevClip.w) * 0.5;
}
#endif
smooth in vec3 vPosition;
smooth in vec2 vTexCoord;
smooth in vec2 vTexCoord2;
flat   in vec3 vEmission;
smooth in vec4 vColor;
smooth in mat3 vTBN;
smooth in float vLinearDepth;
#if defined(MOTION)
smooth in vec4 vClipPosition;
smooth in vec4 vPrevClipPosition;
#endif
layout(location = 0) out vec3  FragAlbedo;
layout(location = 1) out vec2  FragNormal;
layout(location = 2) out vec2  FragGeomNormal;
layout(location = 3) out vec4  FragORM;
layout(location = 4) out float FragDepth;
layout(location = 5) out vec3  FragRadiance;
#if defined(MOTION)
layout(location = 6) out vec2  FragVelocity;
#endif
uniform sampler2D uAlbedoMap;
uniform sampler2D uNormalMap;
uniform sampler2D uEmissionMap;
uniform sampler2D uOrmMap;
uniform float uAlphaCutoff;
uniform float uNormalScale;
uniform float uOcclusion;
uniform float uRoughness;
uniform float uMetalness;
uniform float uSpecular;
#define POSITION vPosition
vec2 TEXCOORD  = vec2(0.0);
vec2 TEXCOORD2 = vec2(0.0);
vec3 TANGENT   = vec3(0.0);
vec3 BITANGENT = vec3(0.0);
vec3 NORMAL    = vec3(0.0);
vec3 ALBEDO     = vec3(0.0);
float ALPHA     = 0.0;
vec3 EMISSION   = vec3(0.0);
vec3 NORMAL_MAP = vec3(0.0);
float OCCLUSION = 0.0;
float ROUGHNESS = 0.0;
float METALNESS = 0.0;
float SPECULAR  = 0.0;
int FRAME_INDEX = 0;
int JITTER_INDEX = 0;
float TIME = 0.0;
vec4 SampleAlbedo(vec2 texCoord)
{
return vColor * texture(uAlbedoMap, texCoord);
}
vec3 SampleEmission(vec2 texCoord)
{
vec3 emission = vec3(0.0);
#if !defined(UNLIT) && !defined(DEPTH)
emission = vEmission * texture(uEmissionMap, texCoord).rgb;
#endif
return emission;
}
vec3 SampleNormal(vec2 texCoord)
{
vec3 normal = vec3(0.0);
#if !defined(UNLIT) && !defined(DEPTH)
normal = texture(uNormalMap, texCoord).rgb;
#endif
return normal;
}
vec4 SampleOrm(vec2 texCoord)
{
vec4 ORM = vec4(0.0);
#if !defined(UNLIT) && !defined(DEPTH)
ORM = texture(uOrmMap, texCoord);
ORM.x *= uOcclusion;
ORM.y *= uRoughness;
ORM.z *= uMetalness;
ORM.w  = uSpecular;
#endif
return ORM;
}
void FetchMaterial(vec2 texCoord)
{
vec4 color = vColor * texture(uAlbedoMap, texCoord);
ALBEDO = color.rgb;
ALPHA = color.a;
#if !defined(UNLIT) && !defined(DEPTH)
EMISSION   = vEmission * texture(uEmissionMap, texCoord).rgb;
NORMAL_MAP = texture(uNormalMap, texCoord).rgb;
vec3 ORM   = texture(uOrmMap, texCoord).rgb;
OCCLUSION  = uOcclusion * ORM.x;
ROUGHNESS  = uRoughness * ORM.y;
METALNESS  = uMetalness * ORM.z;
SPECULAR   = uSpecular;
#endif
}
#define fragment()
void SceneFragment(vec2 texCoord, vec2 texCoord2, mat3 tbn, float alphaCutoff, float cutoffSign)
{
#define ALPHA_TEST(alpha) if (cutoffSign * (alpha - alphaCutoff) < 0.0) discard;
TEXCOORD  = texCoord;
TEXCOORD2 = texCoord2;
TANGENT   = tbn[0];
BITANGENT = tbn[1];
NORMAL    = tbn[2];
#if !defined(R3D_NO_AUTO_FETCH)
vec4 color = vColor * texture(uAlbedoMap, texCoord);
ALPHA_TEST(color.a);
ALBEDO = color.rgb;
ALPHA = color.a;
#if !defined(UNLIT) && !defined(DEPTH)
EMISSION   = vEmission * texture(uEmissionMap, texCoord).rgb;
NORMAL_MAP = texture(uNormalMap, texCoord).rgb;
vec3 ORM   = texture(uOrmMap, texCoord).rgb;
OCCLUSION  = uOcclusion * ORM.x;
ROUGHNESS  = uRoughness * ORM.y;
METALNESS  = uMetalness * ORM.z;
SPECULAR   = uSpecular;
#endif
#endif
FRAME_INDEX = uFrame.frameIndex;
JITTER_INDEX = uFrame.jitterIndex;
TIME = uFrame.time;
fragment();
ALPHA_TEST(ALPHA);
#undef ALPHA_TEST
}
void main()
{
SceneFragment(vTexCoord, vTexCoord2, vTBN, uAlphaCutoff, 1.0);
mat3 TBN = mat3(TANGENT, BITANGENT, NORMAL);
vec3 N = normalize(TBN * M_NormalScale(NORMAL_MAP * 2.0 - 1.0, uNormalScale));
vec3 gN = NORMAL;
if (!gl_FrontFacing) N = -N, gN = -gN;
FragAlbedo     = ALBEDO;
FragNormal     = M_EncodeOctahedral(N);
FragGeomNormal = M_EncodeOctahedral(gN);
FragORM        = vec4(OCCLUSION, ROUGHNESS, METALNESS, SPECULAR);
FragDepth      = vLinearDepth;
FragRadiance   = EMISSION;
#if defined(MOTION)
FragVelocity   = T_Velocity(vClipPosition, vPrevClipPosition);
#endif
}
