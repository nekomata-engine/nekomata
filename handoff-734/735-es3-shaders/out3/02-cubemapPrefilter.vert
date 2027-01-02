#version 300 es
precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;

layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec2 aTexCoord;
uniform mat4 uMatProj;
uniform mat4 uMatView;
out vec3 vPosition;
out vec2 vTexCoord;
void main()
{
vPosition = aPosition;
vTexCoord = aTexCoord;
gl_Position = uMatProj * uMatView * vec4(vPosition, 1.0);
}
