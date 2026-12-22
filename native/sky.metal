inline float3 flightRay(float2 p,constant float* s){
    float3 forward=float3(s[23],s[24],s[25]);
    float3 right=float3(s[26],s[27],s[28]),up=float3(s[29],s[30],s[31]);
    return normalize(forward+(right*(p.x-s[32])+up*(s[33]-p.y))/s[34]);
}
inline float3x3 chartBasis(constant float* s){
    return float3x3(float3(s[19],s[20],s[21]),float3(s[22],s[23],s[24]),float3(s[25],s[26],s[27]));
}
inline float3 chartSun(){return normalize(float3(-.62f,.72f,.39f));}

// Sample the view at texel centres in the same logical coordinates as
// bgFragment, independent of Retina scale. No history to reset on camera cuts.
kernel void skyView(constant float* s [[buffer(0)]],texture2d<float> table [[texture(0)]],
                    texture2d<float,access::write> sky [[texture(1)]],
                    uint2 gid [[thread_position_in_grid]]){
    float2 size=float2(sky.get_width(),sky.get_height());
    float2 p=(float2(gid)+.5f)*float2(s[0],s[1])/size;
    float3 eye,ray,sun;
    if(s[2]<1.5f){
        eye=s[10]>.5f ? -float3(s[35],s[36],s[37]) : float3(s[20],s[21]+s[8]+s[9],s[22]);
        ray=flightRay(p,s);
        sun=float3(s[39],s[40],s[41]);
    }else{
        // The map can move inside the globe. Like chartSphere, omit its back faces.
        eye=-float3(s[8],s[9],s[10]);
        if(length(eye)<=s[11]){
            sky.write(float4(0),gid);
            return;
        }
        ray=normalize(float3(p.x-s[16],s[17]-p.y,s[18]));
        sun=transpose(chartBasis(s))*chartSun();
    }
    float pixel=(s[1]/size.y)/(s[2]<1.5f?s[34]:s[18]);
    sky.write(clearAir(eye*.001f,ray,sun,table,pixel),gid);
}

// Surface paint and stars use display values. Composite in linear light
// with fixed exposure, then return to the existing unorm display convention.
inline float3 throughAir(float3 paint,float4 air){
    return sqrt(paint*paint*exp(-rayleigh*air.a)+air.rgb*14.f);
}
