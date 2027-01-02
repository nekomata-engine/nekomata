#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

#define STAGE_VERT
#define GEOMETRY
#define BILLBOARD_NONE   0
#define BILLBOARD_FRONT  1
#define BILLBOARD_Y_AXIS 2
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
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec4 aTexCoord;
layout(location = 2) in vec3 aNormal;
layout(location = 3) in vec4 aTangent;
layout(location = 4) in vec4 aColor;
layout(location = 5) in ivec4 aBoneIndices;
layout(location = 6) in vec4 aBoneWeights;
#if defined(MOTION)
layout(location = 7) in vec3 iPrevPosition;
layout(location = 8) in vec4 iPrevRotation;
layout(location = 9) in vec3 iPrevScale;
#endif
layout(location = 10) in vec3 iPosition;
layout(location = 11) in vec4 iRotation;
layout(location = 12) in vec3 iScale;
layout(location = 13) in vec4 iColor;
layout(location = 14) in vec4 iCustom;
smooth out vec3 vPosition;
smooth out vec2 vTexCoord;
smooth out vec2 vTexCoord2;
flat   out vec3 vEmission;
smooth out vec4 vColor;
smooth out mat3 vTBN;
#if defined(GEOMETRY) || defined(FORWARD) || defined(UNLIT)
smooth out float vLinearDepth;
#endif
#if defined(MOTION)
smooth out vec4 vClipPosition;
smooth out vec4 vPrevClipPosition;
#endif
#if defined(DECAL)
smooth out mat4 vDecalProjection;
smooth out mat3 vDecalAxes;
#endif
uniform sampler2D uBoneMatricesTex;
#if defined(MOTION)
uniform sampler2D uPrevBoneMatricesTex;
uniform mat4 uMatPrevModel;
#endif
uniform mat4 uMatModel;
uniform mat4 uMatNormal;
uniform vec4 uAlbedoColor;
uniform vec3 uEmissionColor;
uniform float uEmissionEnergy;
uniform vec2 uTexCoordOffset;
uniform vec2 uTexCoordScale;
uniform bool uInstancing;
#if !defined(DECAL)
uniform bool uSkinning;
uniform int uBillboard;
#endif
#if defined(DEPTH)
uniform mat4 uMatInvView;
uniform mat4 uMatViewProj;
#endif
mat4 BoneMatrix(sampler2D bones, int boneID)
{
int baseIndex = 4 * boneID;
vec4 row0 = texelFetch(bones, ivec2(baseIndex + 0, 0), 0);
vec4 row1 = texelFetch(bones, ivec2(baseIndex + 1, 0), 0);
vec4 row2 = texelFetch(bones, ivec2(baseIndex + 2, 0), 0);
vec4 row3 = texelFetch(bones, ivec2(baseIndex + 3, 0), 0);
return transpose(mat4(row0, row1, row2, row3));
}
mat4 SkinMatrix(sampler2D bones, ivec4 boneIDs, vec4 weights)
{
return weights.x * BoneMatrix(bones, boneIDs.x) +
weights.y * BoneMatrix(bones, boneIDs.y) +
weights.z * BoneMatrix(bones, boneIDs.z) +
weights.w * BoneMatrix(bones, boneIDs.w);
}
#if defined(DECAL)
mat4 MatrixTransform(vec3 translation, vec4 quat, vec3 scale)
{
float xx = quat.x * quat.x;
float yy = quat.y * quat.y;
float zz = quat.z * quat.z;
float xy = quat.x * quat.y;
float xz = quat.x * quat.z;
float yz = quat.y * quat.z;
float wx = quat.w * quat.x;
float wy = quat.w * quat.y;
float wz = quat.w * quat.z;
return mat4(
scale.x * (1.0 - 2.0 * (yy + zz)), scale.x * 2.0 * (xy + wz),         scale.x * 2.0 * (xz - wy),         0.0,
scale.y * 2.0 * (xy - wz),         scale.y * (1.0 - 2.0 * (xx + zz)), scale.y * 2.0 * (yz + wx),         0.0,
scale.z * 2.0 * (xz + wy),         scale.z * 2.0 * (yz - wx),         scale.z * (1.0 - 2.0 * (xx + yy)), 0.0,
translation.x,                     translation.y,                     translation.z,                     1.0
);
}
#endif
void BillboardFront(inout vec3 position, inout vec3 normal, inout vec3 tangent, vec3 center, mat4 invView)
{
vec3 right = invView[0].xyz;
vec3 up = invView[1].xyz;
vec3 forward = invView[2].xyz;
vec3 localPos = position - center;
vec3 localNormal = normal;
vec3 localTangent = tangent;
position = center + localPos.x*right + localPos.y*up + localPos.z*forward;
normal = localNormal.x*right + localNormal.y*up + localNormal.z*forward;
tangent = localTangent.x*right + localTangent.y*up + localTangent.z*forward;
}
void BillboardYAxis(inout vec3 position, inout vec3 normal, inout vec3 tangent, vec3 center, mat4 invView)
{
vec3 cameraPos = vec3(invView[3]);
vec3 upVector = vec3(0, 1, 0);
vec3 look = normalize(cameraPos - center);
vec3 right = normalize(cross(upVector, look));
vec3 front = normalize(cross(right, upVector));
vec3 localPos = position - center;
vec3 localNormal = normal;
vec3 localTangent = tangent;
position = center + localPos.x*right + localPos.y*upVector + localPos.z*front;
normal = localNormal.x*right + localNormal.y*upVector + localNormal.z*front;
tangent = localTangent.x*right + localTangent.y*upVector + localTangent.z*front;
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
#define MATRIX_MODEL    uMatModel
#define MATRIX_NORMAL   mat3(uMatNormal)
#if defined(DEPTH)
#   define MATRIX_INV_VIEW          uMatInvView
#   define MATRIX_VIEW_PROJECTION   uMatViewProj
#else
#   define MATRIX_INV_VIEW          uView.invView
#   define MATRIX_VIEW_PROJECTION   uView.viewProj
#endif
vec3 POSITION  = vec3(0.0);
vec2 TEXCOORD  = vec2(0.0);
vec2 TEXCOORD2 = vec2(0.0);
vec3 EMISSION  = vec3(0.0);
vec4 COLOR     = vec4(0.0);
vec4 TANGENT   = vec4(0.0);
vec3 NORMAL    = vec3(0.0);
vec3 INSTANCE_POSITION = vec3(0.0);
vec4 INSTANCE_ROTATION = vec4(0.0);
vec3 INSTANCE_SCALE    = vec3(0.0);
vec4 INSTANCE_COLOR    = vec4(0.0);
vec4 INSTANCE_CUSTOM   = vec4(0.0);
int FRAME_INDEX = 0;
float TIME = 0.0;
#define vertex()
void SceneVertexInputs(vec3 instancePosition, vec4 instanceRotation, vec3 instanceScale, int frameIndex, float time)
{
INSTANCE_POSITION = instancePosition;
INSTANCE_ROTATION = instanceRotation;
INSTANCE_SCALE    = instanceScale;
INSTANCE_COLOR    = C_SrgbToLinear(iColor);
INSTANCE_CUSTOM   = iCustom;
POSITION  = aPosition;
TEXCOORD  = uTexCoordOffset + aTexCoord.xy * uTexCoordScale;
TEXCOORD2 = aTexCoord.zw;
EMISSION  = uEmissionColor * uEmissionEnergy;
COLOR     = C_SrgbToLinear(aColor) * uAlbedoColor;
TANGENT   = aTangent;
NORMAL    = aNormal;
FRAME_INDEX = frameIndex;
TIME        = time;
}
void SceneVertex()
{
SceneVertexInputs(iPosition, iRotation, iScale, uFrame.frameIndex, uFrame.time);
vertex();
}
#if defined(MOTION_USER_PREVIOUS)
void SceneVertexPrevious()
{
SceneVertexInputs(iPrevPosition, iPrevRotation, iPrevScale, uFrame.frameIndex - 1, uFrame.time - uFrame.deltaTime);
vertex();
}
#endif
void main()
{
#if defined(MOTION_USER_PREVIOUS)
SceneVertexPrevious();
vec3 prevLocalPosition = POSITION;
vec3 prevInstancePosition = INSTANCE_POSITION;
vec4 prevInstanceRotation = INSTANCE_ROTATION;
vec3 prevInstanceScale = INSTANCE_SCALE;
#endif
SceneVertex();
#if defined(MOTION_USER_OFFSET)
vec3 prevLocalPosition = POSITION;
vec3 prevInstancePosition = iPrevPosition + (INSTANCE_POSITION - iPosition);
vec4 prevInstanceRotation = M_QuatMul(M_QuatMul(INSTANCE_ROTATION, M_QuatConj(iRotation)), iPrevRotation);
vec3 prevInstanceScale = iPrevScale * (INSTANCE_SCALE / iScale);
#elif defined(MOTION) && !defined(MOTION_USER_PREVIOUS)
vec3 prevLocalPosition = POSITION;
vec3 prevInstancePosition = iPrevPosition;
vec4 prevInstanceRotation = iPrevRotation;
vec3 prevInstanceScale = iPrevScale;
#endif
vec3 billboardCenter = vec3(MATRIX_MODEL[3]);
vec3 localPosition = POSITION;
vec3 localNormal = NORMAL;
vec3 localTangent = TANGENT.xyz;
#if !defined(DECAL)
if (uSkinning)
{
mat4 sMatModel = SkinMatrix(uBoneMatricesTex, aBoneIndices, aBoneWeights);
mat3 sMatNormal = mat3(transpose(inverse(sMatModel)));
localPosition = vec3(sMatModel * vec4(localPosition, 1.0));
localNormal = sMatNormal * localNormal;
localTangent = sMatNormal * localTangent;
}
#endif
vec3 finalPosition = vec3(MATRIX_MODEL * vec4(localPosition, 1.0));
vec3 finalNormal = MATRIX_NORMAL * localNormal;
vec3 finalTangent = MATRIX_NORMAL * localTangent;
vec4 finalColor = COLOR;
#if defined(DECAL)
mat4 decalMatModel = MATRIX_MODEL;
#endif
if (uInstancing)
{
billboardCenter += INSTANCE_POSITION;
finalPosition = finalPosition * INSTANCE_SCALE;
finalPosition = M_QuatRotate(INSTANCE_ROTATION, finalPosition);
finalPosition = finalPosition + INSTANCE_POSITION;
finalNormal = M_QuatRotate(INSTANCE_ROTATION, finalNormal);
finalTangent = M_QuatRotate(INSTANCE_ROTATION, finalTangent);
finalColor *= INSTANCE_COLOR;
#if defined(DECAL)
mat4 iMatModel = MatrixTransform(INSTANCE_POSITION, INSTANCE_ROTATION, INSTANCE_SCALE);
decalMatModel = iMatModel * decalMatModel;
#endif
}
#if !defined(DECAL)
if (uBillboard == BILLBOARD_FRONT)
{
BillboardFront(finalPosition, finalNormal, finalTangent, billboardCenter, MATRIX_INV_VIEW);
}
else if (uBillboard == BILLBOARD_Y_AXIS)
{
BillboardYAxis(finalPosition, finalNormal, finalTangent, billboardCenter, MATRIX_INV_VIEW);
}
#endif
vec3 T = normalize(finalTangent);
vec3 N = normalize(finalNormal);
vec3 B = normalize(cross(N, T) * TANGENT.w);
vPosition = finalPosition;
vTexCoord = TEXCOORD;
vTexCoord2 = TEXCOORD2;
vEmission = EMISSION;
vColor = finalColor;
vTBN = mat3(T, B, N);
#if defined(GEOMETRY) || defined(FORWARD) || defined(UNLIT)
vLinearDepth = -(uView.view * vec4(vPosition, 1.0)).z;
#endif
gl_Position = MATRIX_VIEW_PROJECTION * vec4(vPosition, 1.0);
#if defined(DEPTH)
gl_ClipDistance[0] = gl_Position.w - 0.05;
#endif
#if defined(MOTION)
vec3 prevPosition = prevLocalPosition;
if (uSkinning) prevPosition = vec3(SkinMatrix(uPrevBoneMatricesTex, aBoneIndices, aBoneWeights) * vec4(prevPosition, 1.0));
prevPosition = vec3(uMatPrevModel * vec4(prevPosition, 1.0));
if (uInstancing)
{
prevPosition = M_QuatRotate(prevInstanceRotation, prevPosition * prevInstanceScale) + prevInstancePosition;
}
if (uBillboard != BILLBOARD_NONE)
{
vec3 prevCenter = vec3(uMatPrevModel[3]) + (uInstancing ? prevInstancePosition : vec3(0.0));
vec3 n = vec3(0.0), t = vec3(0.0);
if (uBillboard == BILLBOARD_FRONT) BillboardFront(prevPosition, n, t, prevCenter, MATRIX_INV_VIEW);
else BillboardYAxis(prevPosition, n, t, prevCenter, MATRIX_INV_VIEW);
}
vClipPosition = uTemporal.viewProj * vec4(vPosition, 1.0);
vPrevClipPosition = uTemporal.prevViewProj * vec4(prevPosition, 1.0);
#endif
#if defined(DECAL)
vDecalProjection = inverse(decalMatModel) * MATRIX_INV_VIEW;
vDecalAxes[0] = normalize(decalMatModel[0].xyz);
vDecalAxes[1] = normalize(decalMatModel[1].xyz);
vDecalAxes[2] = normalize(decalMatModel[2].xyz);
#endif
}
