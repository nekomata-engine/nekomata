#version 100
precision mediump float;
varying vec2 fragTexCoord;
uniform sampler2D texture0;

void main() {
  // Past the right edge of the picture for the last few columns.
  vec2 place = fragTexCoord + vec2(0.02, 0.0);
  gl_FragColor = vec4(1.0 - texture2D(texture0, place).rgb, 1.0);
}
