#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

const vec2 positions[3] = vec2[]
(
vec2(-1.0, -1.0),
vec2( 3.0, -1.0),
vec2(-1.0,  3.0)
);
out vec2 vTexCoord;
void main()
{
gl_Position = vec4(positions[gl_VertexID], 1.0, 1.0);
vTexCoord = (gl_Position.xy * 0.5) + 0.5;
}
