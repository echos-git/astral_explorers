inline float3 bodyAxes(float3 n,float2 spin){
    return float3(n.x*spin.y-n.y*spin.x,n.y*spin.y+n.x*spin.x,n.z);
}
inline float3x3 flightBasis(constant float* s){
    return float3x3(float3(s[43],s[44],s[45]),float3(s[46],s[47],s[48]),float3(s[49],s[50],s[51]));
}
inline float3 flightRay(float2 p,constant float* s){
    float3 forward=float3(s[23],s[24],s[25]);
    float3 right=float3(s[26],s[27],s[28]),up=float3(s[29],s[30],s[31]);
    return normalize(forward+(right*(p.x-s[32])+up*(s[33]-p.y))/s[34]);
}
inline float3x3 chartBasis(constant float* s){
    return float3x3(float3(s[19],s[20],s[21]),float3(s[22],s[23],s[24]),float3(s[25],s[26],s[27]));
}
inline float3 chartSun(){return normalize(float3(-.62f,.72f,.39f));}

// Paint is authored in display values. Give the foreground a gentler
// aerial perspective than the solar exposure used to light the sky.
inline float surfaceExposure(float mass){
    // Reserve full sky brightness for long tangents through the limb.
    return mix(3.f,14.f,smoothstep(30.f,130.f,mass));
}
inline float3 rollOff(float3 color){
    float3 excess=max(color-.68f,0.f);
    return color-excess*excess/(.32f+excess);
}

// Sample the view at texel centres in the same logical coordinates as
// bgFragment, independent of Retina scale. No history to reset on camera cuts.
kernel void skyView(constant float* s [[buffer(0)]],texture2d<float> table [[texture(0)]],
                    texture2d<float,access::write> sky [[texture(1)]],
                    texture3d<float> noise [[texture(2)]],
                    texture2d<float,access::write> surface [[texture(3)]],
                    texturecube<float> weather [[texture(4)]],
                    texture2d<float,access::write> skyCloud [[texture(5)]],
                    uint2 gid [[thread_position_in_grid]]){
    float2 size=float2(sky.get_width(),sky.get_height());
    float2 p=(float2(gid)+.5f)*float2(s[0],s[1])/size;
    float3 eye,ray,sun;
    float3x3 basis;
    float2 spin;
    if(s[2]<1.5f){
        eye=s[10]>.5f ? -float3(s[35],s[36],s[37]) : float3(s[20],s[21]+s[8]+s[9],s[22]);
        basis=flightBasis(s);
        spin=float2(s[52],s[53]);
        ray=flightRay(p,s);
        sun=float3(s[39],s[40],s[41]);
    }else{
        // The map can move inside Vale, where the terrain mesh is hidden.
        eye=-float3(s[8],s[9],s[10]);
        if(length(eye)<=s[11]){
            sky.write(float4(0),gid);
            skyCloud.write(float4(1),gid);
            surface.write(float4(0,0,0,1),gid);
            return;
        }
        ray=normalize(float3(p.x-s[16],s[17]-p.y,s[18]));
        basis=chartBasis(s);
        spin=float2(sin(s[28]),cos(s[28]));
        sun=transpose(basis)*chartSun();
    }
    float pixel=(s[1]/size.y)/(s[2]<1.5f?s[34]:s[18]);
    eye*=.001f;
    float eyeHeight=s[2]<1.5f&&s[10]<.5f ? s[12]*.001f : 0.f;
    AirPath path=airPath(eye,ray,pixel,eyeHeight);
    if(path.start>=path.end){
        sky.write(float4(0),gid);
        skyCloud.write(float4(1),gid);
        surface.write(float4(0,0,0,1),gid);
        return;
    }
    float4 air=clearAir(path,ray,sun,table);
    // Transform the small impact vector instead of rotating an interplanetary
    // position in single precision. Distances along the ray stay unchanged.
    // Apply wind once to the entire ray and its shadow projection.
    CloudWind wind=cloudWind(spin);
    AirPath fixedPath=path;
    fixedPath.closest=bodyAxes(basis*path.closest,wind.rotation);
    float3 fixedRay=bodyAxes(basis*ray,wind.rotation);
    float3 fixedSun=bodyAxes(basis*sun,wind.rotation);
    float origin=dot(eye,ray);
    int quality=int(s[s[2]<1.5f?18:30]);
    CloudLight cloud=marchClouds(fixedPath,fixedRay,fixedSun,pixel,origin,noise,weather,wind.shear,quality);
    float groundLight=cloud.foreground;
    float3 terrain=surfaceExposure(air.a)*air.rgb;
    air.rgb*=14.f;
    if(quality>=CloudsBalanced&&path.end<0.f&&groundLight>.01f){
        float footprint=pixel*max(0.f,path.end-origin);
        groundLight*=cloudShadow(fixedPath.closest+path.end*fixedRay,fixedSun,footprint,noise,weather,wind.shear);
    }
    if(cloud.transmission<1.f){
        // Integrate the air in front of the opacity-weighted cloud depth
        // once, so a thick cloud hides the far sky but keeps foreground haze.
        float t=cloud.distance/(1.f-cloud.transmission);
        path.end=clamp(t,path.start,path.end);
        float4 front=integrateAir(path,ray,sun,table,10);
        float3 pCloud=path.closest+path.end*ray;
        float h=max(0.f,length(pCloud)-valeRadius);
        float along=dot(pCloud,sun);
        float daylight=smoothstep(-.14f,.18f,along/valeRadius);
        float3 ambient=mix(float3(.013f,.018f,.035f),float3(.64f,.8f,1.f),daylight);
        float phase=.72f+.19f*pow(max(.18f,1.25f-dot(ray,sun)),-1.5f);
        float3 light=ambient*cloud.ambient+phase*sunlight(h,along,table)*cloud.direct;
        // Cloud tops and the air between the eye and a cloud keep the
        // same light on both sides of the terrain silhouette.
        float3 cloudLight=14.f*front.rgb*(1.f-cloud.transmission)+light*exp(-rayleigh*front.a);
        air.rgb=air.rgb*cloud.transmission+cloudLight;
        // Reuse the opacity-weighted lighting, keeping only the share
        // from the near interval for terrain. No second cloud march.
        float share=(1.f-cloud.foreground)/(1.f-cloud.transmission);
        terrain=terrain*cloud.foreground+cloudLight*share;
    }
    sky.write(float4(rollOff(air.rgb),air.a),gid);
    skyCloud.write(float4(cloud.transmission),gid);
    // Store radiance in display space to retain dark tones in RGBA8.
    surface.write(float4(sqrt(rollOff(terrain)),groundLight),gid);
}

struct SkyLight {
    float3 radiance, transmission;
};
// Surface paint and stars use display values. Composite in linear light
// with fixed exposure, then return to the existing unorm display convention.
inline float3 throughAir(float3 paint,SkyLight air,float fade=1.f){
    float3 base=paint*paint;
    return sqrt(mix(base,base*air.transmission+air.radiance,fade));
}
