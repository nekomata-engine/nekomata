#version 330

// The light of scenes/mixed.lua, which describes it. light_es.fs is the same
// for GLSL ES.

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;

out vec4 finalColor;

// The same in both files from here on.

void main() {
    // The centre of the picture is 0, its edges are 1 away on each axis.
    vec2 p = fragTexCoord * 2.0 - 1.0;
    float d = dot(p, p);

    // Warm in the middle, darker and cooler towards the corners.
    vec3 light = vec3(1.0, 0.95, 0.85) + vec3(0.0, 0.05, 0.15) * d - 0.25 * d;
    vec3 game = texture(texture0, fragTexCoord).rgb;
    finalColor = vec4(game * light, 1.0);
}
