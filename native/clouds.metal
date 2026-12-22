// A small, periodic 3D field reused at weather, formation and erosion scales.
// These lattice searches run only at initialization. The march uses filtered
// texture reads, including across the poles and the texture's repeat edges.
inline float3 cellRandom(int3 cell,int period){
    uint3 c=uint3((cell+period)%period);
    uint n=c.x*1597334677u^c.y*3812015801u^c.z*2798796415u;
    n=(n^(n>>16))*2246822519u;
    n=(n^(n>>13))*3266489917u;
    n^=n>>16;
    return float3(uint3(n,n>>10,n>>20)&1023u)/1023.f;
}
inline float cloudNoise(float3 uv,int period){
    float3 p=uv*float(period),f=fract(p);
    int3 base=int3(floor(p));
    f=f*f*(3.f-2.f*f);
    float value=0.f;
    for(int i=0;i<8;++i){
        int3 offset=int3(i&1,(i>>1)&1,i>>2);
        float3 w=mix(1.f-f,f,float3(offset));
        value+=w.x*w.y*w.z*cellRandom(base+offset,period).x;
    }
    return value;
}
inline float billows(float3 uv,int period){
    float3 p=uv*float(period),f=fract(p);
    int3 base=int3(floor(p));
    float nearest=1.f;
    for(int z=-1;z<=1;++z)
        for(int y=-1;y<=1;++y)
            for(int x=-1;x<=1;++x){
                int3 offset=int3(x,y,z);
                float3 d=float3(offset)+cellRandom(base+offset,period)-f;
                nearest=min(nearest,dot(d,d));
            }
    return 1.f-sqrt(nearest);
}
kernel void bakeClouds(texture3d<float,access::write> volume [[texture(0)]],
                       uint3 gid [[thread_position_in_grid]]){
    float3 uv=(float3(gid)+.5f)/float(volume.get_width());
    float base=.55f*cloudNoise(uv,4)+.26f*cloudNoise(uv,8)+.13f*cloudNoise(uv,16)+.06f*cloudNoise(uv,32);
    float detail=.62f*billows(uv,7)+.27f*billows(uv,14)+.11f*billows(uv,28);
    volume.write(float4(base,detail,0,1),gid);
}

constant float cloudBase=valeRadius+3.1f;
constant float cloudTop=valeRadius+5.8f;
constexpr sampler cloudSampler(coord::normalized,filter::linear,mip_filter::linear,address::repeat);

inline float cloudHeight(float3 p){
    return (length(p)-cloudBase)/(cloudTop-cloudBase);
}
inline float cloudDensity(float3 p,float h,float lod,texture3d<float> noise,bool detail){
    if(h<=0.f||h>=1.f)return 0.f;
    float coverage=noise.sample(cloudSampler,p/371.f+float3(.17f,.32f,.84f),level(max(0.f,lod-3.f))).r;
    float2 shape=noise.sample(cloudSampler,p/37.f,level(lod)).rg;
    float envelope=smoothstep(0.f,.16f,h)*(1.f-smoothstep(.42f,1.f,h));
    float density=1.45f*(coverage-.5f)+.92f*(shape.r-.5f)+.54f*(shape.g-.5f)+.32f*envelope-.31f;
    if(density<=0.f)return 0.f;
    if(detail){
        float2 erosion=noise.sample(cloudSampler,p/4.7f,level(lod+3.f)).rg;
        density-=.31f-.27f*erosion.g-.18f*erosion.r;
    }else{
        density-=.08f;
    }
    return saturate(4.3f*density)*envelope;
}

// A ray may encounter both sides of the shell, start inside the layer,
// or stop at the ground. March only the occupied intervals, skipping the
// central gap entirely. All positions here rotate with Vale.
struct CloudLight {
    float direct, ambient, distance, transmission;
};
inline CloudLight marchClouds(AirPath path,float3 ray,float3 sun,float footprint,
                              float jitter,texture3d<float> noise){
    CloudLight cloud={0.f,0.f,0.f,1.f};
    float side2=dot(path.closest,path.closest);
    float outer=sqrt(max(0.f,cloudTop*cloudTop-side2));
    float inner=sqrt(max(0.f,cloudBase*cloudBase-side2));
    float start=max(path.start,-outer),end=min(path.end,outer);
    float nearSpan=max(0.f,min(end,-inner)-start);
    float farStart=max(start,inner);
    float span=nearSpan+max(0.f,end-farStart);
    if(span<=0.f)return cloud;
    // Space samples progressively farther apart from entry, independent of
    // the exit distance. A changing exit near tangency must not slide all
    // the samples at the front. 104 steps cover the longest chord (115 km).
    float offset=0.f,through=1.f;
    for(int i=0;i<104;++i){
        if(offset>=span)break;
        float ds=min(.13f+.035f*offset,span-offset);
        float lod=log2(max(.25f*ds,footprint)*float(noise.get_width())/37.f);
        float x=offset+jitter*ds;
        offset+=ds;
        float t=x<nearSpan ? start+x : farStart+(x-nearSpan);
        float3 p=path.closest+t*ray;
        float h=cloudHeight(p);
        float density=cloudDensity(p,h,lod,noise,true);
        if(density<=0.f)continue;
        // Estimate self-shadow with cheaper, progressively wider sun probes.
        float shadow=0.f;
        for(int j=0;j<3;++j){
            float width=.36f*float(1<<j);
            float3 q=p+sun*(1.5f*width-.36f);
            shadow+=width*cloudDensity(q,cloudHeight(q),max(lod,float(j)),noise,false);
        }
        float weight=through*(1.f-exp(-3.4f*density*ds));
        through-=weight;
        // Ground hides the far interval over part of a horizon texel.
        // Apply that coverage to the result, keeping extinction along
        // the unobstructed ray independent of the covered area.
        if(x>=nearSpan)weight*=path.skyFraction;
        cloud.direct+=weight*exp(-2.7f*shadow);
        cloud.ambient+=weight*(.15f+.25f*h);
        cloud.distance+=weight*t;
        cloud.transmission-=weight;
        if(through<.01f)break;
    }
    return cloud;
}

// Project a soft shadow onto the reference surface. The same coverage and
// height profile determine the shadow and visible cloud, including at dusk.
inline float cloudShadow(float3 ground,float3 sun,float footprint,texture3d<float> noise){
    float b=dot(ground,sun);
    if(b<=0.f)return 1.f;
    float lod=max(0.f,log2(max(.01f,footprint)*float(noise.get_width())/37.f));
    float depth=0.f;
    for(int j=0;j<3;++j){
        float h=(float(j)+.5f)/3.f;
        float r=mix(cloudBase,cloudTop,h);
        float t=sqrt(b*b+(r-valeRadius)*(r+valeRadius))-b;
        depth+=cloudDensity(ground+t*sun,h,lod,noise,false);
    }
    return 1.f-.53f*smoothstep(0.f,.3f*valeRadius,b)*(1.f-exp(-2.f*depth));
}
