#version 300 es
#extension GL_OES_EGL_image_external_essl3 : require
precision highp float;

uniform samplerExternalOES picture;
in vec2 spot;
out vec4 color;

// The video holds colors as a screen shows them. The eye's image wants them as light, and
// OpenXR turns them back.
vec3 as_light(vec3 shown) {
    vec3 dark = shown / 12.92;
    vec3 bright = pow((shown + 0.055) / 1.055, vec3(2.4));
    return mix(dark, bright, step(0.04045, shown));
}

void main() {
    color = vec4(as_light(texture(picture, spot).rgb), 1.0);
}
