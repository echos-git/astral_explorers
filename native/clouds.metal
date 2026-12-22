// A small, periodic 3D field reused at formation and erosion scales.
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

// Work in body directions, including at the poles and across cube edges.
// The signs invert Metal's cube lookup for the +X,-X,+Y,-Y,+Z,-Z faces.
inline float3 weatherDirection(float2 uv,uint face){
    float u=uv.x,v=uv.y;
    switch(face){
        case 0:return float3(1,-v,-u);
        case 1:return float3(-1,-v,u);
        case 2:return float3(u,1,v);
        case 3:return float3(u,-1,-v);
        case 4:return float3(u,-v,1);
        default:return float3(-u,-v,-1);
    }
}

// Turn a broad front around a pressure centre. Vary the turn with
// distance so a band passing the centre curls into a trailing arm.
inline float3 cyclone(float3 n,float3 pole,float strength){
    float c=dot(n,pole);
    float angle=strength*exp(-18.f*(1.f-c));
    return pole*c+(n-pole*c)*cos(angle)+cross(pole,n)*sin(angle);
}
inline float weatherNoise(float3 p){
    return cloudNoise(fract(p/64.f),64);
}
kernel void bakeWeather(texturecube<float,access::write> globe [[texture(0)]],
                        uint3 gid [[thread_position_in_grid]]){
    float2 uv=(float2(gid.xy)+.5f)*(2.f/float(globe.get_width()))-1.f;
    float3 n=normalize(weatherDirection(uv,gid.z));
    float3 q=cyclone(n,normalize(float3(.45f,1.f,.23f)),4.6f);
    q=cyclone(q,normalize(float3(-.71f,.67f,-.39f)),-5.4f);
    q=cyclone(q,normalize(float3(-.48f,-.52f,.68f)),4.f);
    q=cyclone(q,normalize(float3(.92f,-.19f,-.32f)),-4.8f);

    // A warped pressure field gives long, broken fronts. Independently
    // varying moisture and instability allow both thin decks and tall towers.
    float3 bend=float3(weatherNoise(q*5.f+4.f),weatherNoise(q*5.f+17.f),weatherNoise(q*5.f-10.f));
    float3 field=q+.23f*(bend-.5f);
    float pressure=weatherNoise(field*4.4f+7.f);
    float fine=weatherNoise(field*17.1f-5.f);
    float front=1.f-smoothstep(.025f,.15f,abs(pressure+.13f*(fine-.5f)-.5f));
    float moisture=.27f*(weatherNoise(field*3.1f-3.f)-.5f)+.19f*(weatherNoise(q*2.8f-18.f)-.5f);
    float broken=weatherNoise(field*9.2f+11.f);
    float humidity=.475f+moisture+.37f*(broken-.5f)+.24f*(fine-.5f)+.185f*(front-.38f);
    float towers=saturate(.62f+1.7f*(bend.z-.5f)+.4f*(broken-.5f)-.19f*front);
    float2 flow=float2(weatherNoise(field*13.1f+23.f),weatherNoise(field*15.4f-25.f));
    globe.write(float4(humidity,towers,flow),gid.xy,gid.z);
}

constant float cloudBase=valeRadius+3.1f;
constant float cloudTop=valeRadius+5.8f;
constexpr sampler cloudSampler(coord::normalized,filter::linear,mip_filter::linear,address::repeat);

inline float cloudHeight(float3 p){
    return (length(p)-cloudBase)/(cloudTop-cloudBase);
}
// Both views supply sin and cos of Vale's rotation in mission time.
// Let the layer drift by up to 0.06 radians, with a smaller, out-of-phase
// shift of the billows within each front. The cycle joins smoothly at warp.
struct CloudWind { float2 rotation, shear; };
inline CloudWind cloudWind(float2 spin){
    float2 rotation=normalize(spin+.06f*spin.x*float2(spin.y,-spin.x));
    return {rotation,.2f*float2(spin.x,1.f-spin.y)};
}
inline float4 cloudWeather(float3 p,float lod,texturecube<float> weather,float2 shear){
    constexpr sampler globe(coord::normalized,filter::linear,mip_filter::linear);
    // A weather texel spans roughly eight 96³ formation texels.
    float4 field=weather.sample(globe,p,level(max(0.f,lod-3.f)));
    field.ba+=shear*(.5f+field.g);
    return field;
}
inline float cloudDensity(float3 p,float h,float lod,texture3d<float> noise,float4 weather,bool detail){
    // The envelope vanishes outside the local layer. Skip both volume reads.
    float top=.6f+.4f*weather.g;
    if(h<=.01f||h>=top)return 0.f;
    // Rotate the shape lattice away from the erosion axes. The two local
    // wind components bend it differently on opposite sides of a front.
    float2 d=(weather.ba-.5f)*30.f;
    float3 shapePos=(2.f*(p+p.yzx)-p.zxy)/3.f+float3(d,.64f*d.x-.76f*d.y);
    float2 shape=noise.sample(cloudSampler,shapePos/37.f,level(lod)).rg;
    float envelope=smoothstep(.01f,.16f,h)*(1.f-smoothstep(.36f*top,top,h));
    float density=1.34f*(weather.r-.5f)+.92f*(shape.r-.5f)+.54f*(shape.g-.5f)+.32f*envelope-.31f;
    if(density<=0.f)return 0.f;
    if(detail){
        float2 erosion=noise.sample(cloudSampler,p/4.7f,level(lod+3.f)).rg;
        density-=max(0.f,.31f-.27f*erosion.g-.18f*erosion.r);
    }else{
        density-=.08f;
    }
    return saturate(4.3f*density)*envelope;
}

// A ray may encounter both sides of the shell, start inside the layer,
// or stop at the ground. March only the occupied intervals, skipping the
// central gap entirely. Positions here follow the cloud layer.
struct CloudLight {
    float direct, ambient, distance, transmission, foreground;
};
// Keep these values aligned with CloudQuality in src/clouds.rs.
enum CloudQuality { CloudsOff, CloudsFast, CloudsBalanced, CloudsHigh };
inline CloudLight marchClouds(AirPath path,float3 ray,float3 sun,float pixel,
                              float origin,texture3d<float> noise,texturecube<float> weather,
                              float2 shear,int quality){
    CloudLight cloud={0.f,0.f,0.f,1.f,1.f};
    if(quality==CloudsOff)return cloud;
    float side2=dot(path.closest,path.closest);
    float outer=sqrt(max(0.f,cloudTop*cloudTop-side2));
    float inner=sqrt(max(0.f,cloudBase*cloudBase-side2));
    float start=max(path.start,-outer),end=min(path.end,outer);
    // Stop at the inner sphere and resume on the far side. A step across
    // the gap would change which side is sampled as the camera climbs.
    float through=1.f;
    float t=start;
    bool high=quality==CloudsHigh, fast=quality==CloudsFast;
    float spacing=high?.125f:(fast?.48f:.19f);
    float limit=high?.35f:(fast?.85f:.44f);
    float filterWidth=high?.035f:(fast?.72f:.105f);
    // The longest chord in the layer is 114.27 km. At 125 m minimum
    // spacing even the two clipped end steps fit within this bound.
    for(int i=0;i<920;++i){
        if(t>=-inner&&t<inner)t=inner;
        if(t>=end)break;
        // Grow with the projected width of one sky texel, not the length
        // already marched. Resolve thin edges even on long grazing rays.
        float radius=max(0.f,pixel*(t-origin));
        float step=min(limit,spacing+.65f*radius);
        float ds=min(step,(t<-inner?-inner:end)-t);
        float mid=t+.5f*ds;
        t+=ds;
        // Filter from the ray cone. A short final step must not switch
        // back to a sharper mip as the shell moves past a sample.
        float lod=log2(max(filterWidth,radius*.6f)*float(noise.get_width())/37.f);
        float3 p=path.closest+mid*ray;
        float h=cloudHeight(p);
        float4 coverage=cloudWeather(p,lod,weather,shear);
        float density=cloudDensity(p,h,lod,noise,coverage,!fast);
        if(density<=0.f)continue;
        // Reuse broad weather coverage across the sun probes. Fast
        // estimates overlying mass locally. Balanced samples the core.
        float shadow=density*(1.f-h);
        if(high){
            shadow=0.f;
            for(int j=0;j<3;++j){
                float width=.36f*float(1<<j);
                float3 q=p+sun*(1.5f*width-.36f);
                shadow+=width*cloudDensity(q,cloudHeight(q),max(lod,float(j)),noise,coverage,false);
            }
        }else if(!fast){
            float3 q=p+.72f*sun;
            shadow=.3f*shadow+1.55f*cloudDensity(q,cloudHeight(q),max(lod,1.f),noise,coverage,false);
        }
        float weight=through*(1.f-exp(-3.4f*density*ds));
        through-=weight;
        // Ground hides the far interval over part of a horizon texel.
        // Apply that coverage to the result, keeping extinction along
        // the unobstructed ray independent of the covered area.
        // Vale's highest summit is below cloud base. Only the first
        // interval can occlude terrain, even if this ray misses sea level.
        if(mid>=inner)weight*=path.skyFraction;
        else cloud.foreground=through;
        cloud.direct+=weight*exp(-2.7f*shadow);
        cloud.ambient+=weight*(.15f+.25f*h);
        cloud.distance+=weight*mid;
        cloud.transmission-=weight;
        if(through<.01f)break;
    }
    return cloud;
}

// Project a soft shadow onto the reference surface. The same coverage and
// height profile determine the shadow and visible cloud, including at dusk.
inline float cloudShadow(float3 ground,float3 sun,float footprint,
                          texture3d<float> noise,texturecube<float> weather,float2 shear){
    float b=dot(ground,sun);
    if(b<=0.f)return 1.f;
    float lod=max(0.f,log2(max(.01f,footprint)*float(noise.get_width())/37.f));
    float depth=0.f;
    for(int j=0;j<3;++j){
        float h=(float(j)+.5f)/3.f;
        float r=mix(cloudBase,cloudTop,h);
        float t=sqrt(b*b+(r-valeRadius)*(r+valeRadius))-b;
        float3 q=ground+t*sun;
        float4 coverage=cloudWeather(q,lod,weather,shear);
        depth+=cloudDensity(q,h,lod,noise,coverage,false);
    }
    return 1.f-.53f*smoothstep(0.f,.3f*valeRadius,b)*(1.f-exp(-2.f*depth));
}
