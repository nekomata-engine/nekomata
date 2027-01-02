#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

#define STAGE_FRAG
#define DEPTH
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
smooth in vec3 vPosition;
smooth in vec2 vTexCoord;
smooth in vec2 vTexCoord2;
smooth in vec4 vColor;
uniform sampler2D uAlbedoMap;
uniform float uAlphaCutoff;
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
SceneFragment(vTexCoord, vTexCoord2, mat3(1.0), uAlphaCutoff, 1.0);
}
