#version 300 es
#extension GL_OES_EGL_image_external_essl3 : require
precision highp float;

uniform samplerExternalOES picture;
// Where this eye's half is in the picture: left edge, top edge, width, height.
uniform vec4 part;
// How the PC squeezed this eye across and down: first edge, middle, middle scale, edge scale.
// yume_common's Squeeze has the same sums and explains them.
uniform vec4 across;
uniform vec4 down;
in vec2 place;
out vec4 color;

// The video holds colors as a screen shows them. The eye's image wants them as light, and
// OpenXR turns them back.
vec3 as_light(vec3 shown) {
    vec3 dark = shown / 12.92;
    vec3 bright = pow((shown + 0.055) / 1.055, vec3(2.4));
    return mix(dark, bright, step(0.04045, shown));
}

// Where a place of the eye is in the squeezed video.
float squeezed(float at, vec4 squeeze) {
    float middle_end = squeeze.x + squeeze.y;
    if (at < squeeze.x) {
        return at * squeeze.w;
    }
    float first_edge = squeeze.x * squeeze.w;
    if (at < middle_end) {
        return first_edge + (at - squeeze.x) * squeeze.z;
    }
    return first_edge + squeeze.y * squeeze.z + (at - middle_end) * squeeze.w;
}

void main() {
    vec2 in_the_video = vec2(squeezed(place.x, across), squeezed(place.y, down));
    color = vec4(as_light(texture(picture, part.xy + in_the_video * part.zw).rgb), 1.0);
}
