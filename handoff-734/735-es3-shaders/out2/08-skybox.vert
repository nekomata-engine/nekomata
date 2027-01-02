#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

const vec2 positions[3] = vec2[]
(
vec2(-1.0, -1.0),
vec2( 3.0, -1.0),
vec2(-1.0,  3.0)
);
out vec3 vViewRay;
uniform mat4 uMatInvProj;
uniform mat4 uMatInvView;
void main()
{
vec2 pos = positions[gl_VertexID];
gl_Position = vec4(pos, 1.0, 1.0);
vec4 unprojected = uMatInvProj * vec4(pos, 1.0, 1.0);
vViewRay = mat3(uMatInvView) * unprojected.xyz;
}
