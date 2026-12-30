#version 100

// The load of scenes/shader.lua, which describes it: u_rounds rounds of a
// fixed formula for every pixel. rounds.fs is the same for desktop GLSL.

// Highp, as on desktop, so that a round is the same work everywhere. A GPU
// without it in fragment shaders runs out of speed long before mediump runs
// out of whole numbers to count the rounds with.
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
precision highp int;
#else
precision mediump float;
precision mediump int;
#endif

varying vec2 fragTexCoord;
varying vec4 fragColor;

uniform sampler2D texture0;

uniform float u_rounds;

// The same in both files from here on.

// As many rounds as scenes/shader.lua goes up to. GLSL ES 1.00 wants a loop
// with a constant end, so the loop has this one and leaves at u_rounds.
const int MAX_ROUNDS = 50000;

void main() {
    // The centre of the picture is 0, its edges are 1 away on each axis.
    vec2 p = fragTexCoord * 2.0 - 1.0;

    int rounds = int(u_rounds);
    for (int i = 0; i < MAX_ROUNDS; i++) {
        if (i >= rounds) break;
        // A turn by a fixed angle, then a pull towards a length of 1. The
        // pull keeps p in range whatever the precision, and being cubic it
        // leaves the driver no shortcut through many rounds.
        p = vec2(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y);
        p *= 1.5 - 0.5 * dot(p, p);
    }

    // Dim colors that show where p ended up, behind what the game drew: the
    // readout stays white and yellow.
    vec3 pattern = 0.3 * vec3(0.5 + 0.5 * p, 0.5);
    vec3 game = texture2D(texture0, fragTexCoord).rgb;
    gl_FragColor = vec4(max(game, pattern), 1.0);
}
