#include <metal_stdlib>
using namespace metal;

// Angular distance to the nearest scale division, in degrees.
inline float dialOffset(float angle, float interval) {
    return angle - interval * round(angle / interval);
}

// Integrate a line over a pixel, including lines thinner than a pixel.
inline float dialLine(float d, float radius, float pixel) {
    return saturate(.5f + (radius - abs(d)) / pixel)
         - saturate(.5f - (radius + abs(d)) / pixel);
}

// Stroke the numerals directly in tangent-plane degrees. Bit order starts
// at the top stroke, goes clockwise, then ends with the middle stroke.
constant ushort dialSegments[10] = {
    0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f
};

inline float dialNumber(float2 p, uint value, bool threeDigits, float pixel) {
    const float advance = 3.98f;
    float place = (threeDigits ? 1.f : .5f) - p.x / advance;
    int column = int(floor(place + .5f));
    if (column < 0 || column > (threeDigits ? 2 : 1)) return 0.f;
    float x = (float(column) - place) * advance;
    float y = p.y;
    uint digit = (value / (column == 0 ? 1u : column == 1 ? 10u : 100u)) % 10u;
    if (digit == 1u) {
        float shaft = dialLine(x, .4f, pixel) * dialLine(y, 2.54f, pixel);
        float hook = dialLine(y - .83f*x - 2.12f, .47f, pixel)
                   * dialLine(x + .5f, .59f, pixel);
        return max(shaft, hook);
    }
    ushort bits = dialSegments[digit];
    uint horizontal = abs(y) < 1.06f ? 64u : (y > 0.f ? 1u : 8u);
    uint vertical = y > 0.f ? (x > 0.f ? 2u : 32u) : (x > 0.f ? 4u : 16u);
    float dx = abs(x) - 1.17f;
    float dy = min(abs(y), abs(abs(y) - 2.12f));
    float h = (bits & horizontal) ? length(float2(max(0.f, dx), dy)) : 8.f;
    float v = (bits & vertical) ? length(float2(dx, max(0.f, abs(y) - 2.12f))) : 8.f;
    return dialLine(min(h, v), .41f, pixel);
}

float3 navball(float2 xy, constant float* s) {
    // View axes are given in local east, up, north components. The center
    // looks straight down the rocket's nose, regardless of chase-camera pose.
    float3 right = float3(s[74], s[75], s[76]);
    float3 up = float3(s[77], s[78], s[79]);
    float front = sqrt(max(0.f, 1.f - dot(xy, xy)));
    float3 v = normalize(xy.x*right + xy.y*up + front*cross(right, up));
    const float degrees = 57.295779513f;
    float pitch = asin(clamp(v.y, -1.f, 1.f)) * degrees;
    float latitude = abs(pitch);
    float parallel = max(length(v.xz), .00001f);
    float bearing = atan2(v.x, parallel > .00001f ? v.z : 1.f) * degrees;

    // Differentiate the direction instead of the angles so that rolling
    // past the 180-degree wrap never draws a seam through the scale.
    float3 east = float3(v.z, 0.f, -v.x) / parallel;
    float3 north = cross(v, east);
    float3 dx = dfdx(v)*degrees, dy = dfdy(v)*degrees;
    float px = clamp(length(float2(dot(dx,east), dot(dy,east))), .08f, 6.f);
    float py = clamp(length(float2(dot(dx,north), dot(dy,north))), .08f, 6.f);
    float detail = smoothstep(.11f, .45f, front);
    float pole = smoothstep(83.f, 85.f, latitude);
    float meridian = dialOffset(bearing, 30.f) * parallel;
    float northLine = bearing * parallel;
    float pitchBand = dialOffset(pitch, 30.f);

    const float3 ink = float3(.986f, .988f, .962f);
    float3 sky = mix(float3(.069f,.604f,.936f), float3(.026f,.264f,.624f), abs(v.y));
    float3 ground = mix(float3(.818f,.424f,.185f), float3(.474f,.187f,.067f), abs(v.y));
    float3 enamel = mix(ground, sky, smoothstep(-py, py, pitch));
    float3 color = enamel;

    float minor = dialLine(dialOffset(pitch, 10.f), .185f, py);
    float longitude = dialLine(dialOffset(bearing, 10.f)*parallel, .163f, px);
    longitude *= 1.f - smoothstep(58.f, 74.f, latitude);
    color = mix(color, ink, detail * max(.55f*minor, .37f*longitude));
    float major = max(.83f*dialLine(pitchBand, .34f, py),
                      .76f*dialLine(meridian, .29f, px));
    float ticks = dialLine(dialOffset(pitch-5.f, 10.f), .21f, py)
                * dialLine(meridian, 1.44f, px) * detail;
    color = mix(color, ink, max(major, ticks) * (1.f-pole));

    // The north meridian is wide and keyed in red to remain identifiable
    // during a vertical launch, even with the horizon at the very rim.
    color = mix(color, ink, dialLine(northLine, 1.11f, px) * (1.f-pole));
    color = mix(color, float3(.961f,.211f,.149f),
                dialLine(northLine, .73f, px) * (1.f-pole));
    color = mix(color, ink, .8f*dialLine(latitude-84.f, .33f, py));

    if (latitude < 10.f) {
        float tick5 = dialLine(dialOffset(bearing, 5.f), .22f, px)
                    * dialLine(pitch, 1.53f, py);
        float tick10 = dialLine(dialOffset(bearing, 10.f), .3f, px)
                     * dialLine(pitch, 2.63f, py);
        color = mix(color, ink, max(tick5, tick10));
        color = mix(color, enamel*.55f, .7f*dialLine(pitch, 1.07f, py));
        color = mix(color, ink, dialLine(pitch, .63f, py));
    }

    // Heading numbers sit just above the equator. Pitch numbers interrupt
    // alternate meridians; the lower hemisphere also carries a minus sign.
    bool heading = latitude < 10.f;
    float2 label = heading ? float2(meridian, pitch-6.05f)
                           : float2(dialOffset(bearing-30.f, 60.f)*parallel, pitchBand);
    if (detail > 0.f && latitude < 66.f && abs(label.y) < 3.91f && abs(label.x) < 7.6f
        && (heading || latitude > 24.f)) {
        uint number = heading ? uint(round((bearing+360.f)/30.f))*30u % 360u
                              : uint(round(latitude/30.f))*30u;
        float width = heading ? 6.52f : 4.49f;
        float signInk = 0.f;
        if (pitch < 0.f) {
            signInk = dialLine(label.x+5.31f, 1.15f, px)*dialLine(label.y, .41f, py);
            if (label.x < 0.f) width = 7.1f;
        }
        float field = dialLine(label.x, width, px) * dialLine(label.y, 3.34f, py);
        color = mix(color, enamel*.74f, detail*field);
        float digits = dialNumber(label, number, heading, max(px, py));
        color = mix(color, ink, detail*max(digits, signInk));
    }

    // Curved glass shading stays fixed to the instrument as the ball turns.
    float3 normal = float3(xy, front);
    float reflection = saturate(dot(normal, float3(-.41f,.62f,.669f)));
    float rim = 1.f-smoothstep(.17f,.53f,front);
    color *= (.59f+.41f*sqrt(front)) * (.94f+.09f*xy.y);
    color += float3(.13f,.17f,.20f)*pow(reflection, 17.f);
    color += float3(.32f,.38f,.43f)*pow(reflection, 95.f);
    color += float3(.12f,.18f,.20f)*rim*max(0.f, -xy.x-xy.y);
    return saturate(color);
}
