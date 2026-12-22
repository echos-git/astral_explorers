// Approximate the shadow by projecting the stack axis onto the tangent
// plane. The soft edge broadens with distance from the receiving surface.
inline float stackShadow(float2 point,float3 eye,float3 sun,float altitude,constant float* s){
    float ambient=.61f*glow(point,float2(4.79f,3.5f))*(1.f-smoothstep(1.f,31.f,altitude));
    if(sun.y<=0.f||altitude>=124.f)return ambient;
    float3 tip=eye+float3(s[56],s[57],s[58]);
    float3 base=tip-s[42]*float3(s[62],s[63],s[64]);
    float2 slope=sun.xz/max(.099f,sun.y);
    float2 start=base.xz-slope*(base.y+altitude);
    float2 delta=tip.xz-slope*(tip.y+altitude)-start;
    float along=saturate(dot(point-start,delta)/max(.001f,dot(delta,delta)));
    float radius=1.38f-.91f*smoothstep(.79f,1.f,along);
    float penumbra=.17f+.047f*abs(altitude+mix(base.y,tip.y,along));
    float dark=band(length(point-start-along*delta),radius,penumbra);
    return max(ambient,dark*.549f*smoothstep(0.f,.13f,sun.y)*(1.f-smoothstep(.7f,124.f,altitude)));
}

// Integer rotation scaled by three. Shifting p by a whole texture period
// still shifts every rotated coordinate by a whole number of periods.
inline float3 turnGrain(float3 p){
    return float3(2.f*p.x-2.f*p.y+p.z,p.x+2.f*p.y+2.f*p.z,-2.f*p.x-p.y+2.f*p.z);
}
inline float3 detail(float3 soil,float3 p,float3 block,float aa,bool lunar,texture3d<float> noise){
    constexpr sampler ss(coord::normalized,filter::linear,mip_filter::linear,address::repeat);
    float lod=log2(max(.0001f,aa)*float(noise.get_width()));
    // Vary the color and shape of fields across blocks. These two scales
    // span 32 and 9 blocks, so their phases meet again only after 147 km.
    float3 region=fract(turnGrain(block.yzx)/32.f)+turnGrain(p.yzx)/16384.f;
    float2 wide=noise.sample(ss,region+.41f,level(lod-12.4f)).rg-.5f;
    float3 phase=float3(int3(turnGrain(block.zxy))%9);
    float3 belt=(phase+turnGrain(p.zxy)/512.f)/9.f;
    belt+=wide.yxx*float3(.31f,-.23f,.27f);
    float2 meadow=noise.sample(ss,belt,level(lod-10.5f)).rg-.5f;
    float3 warped=p+wide.xyx*float3(265,-362,213)+meadow.yxy*float3(131,173,-149);
    float2 field=noise.sample(ss,turnGrain(warped)/512.f+.32f,level(lod-7.4f)).rg-.5f;
    float3 q=turnGrain(p)+field.xyx*float3(32,-19,25)+meadow.xyy*float3(-77,93,84);
    float2 patch=noise.sample(ss,q/128.f,level(lod-5.4f)).rg-.5f;
    float3 r=turnGrain(q.zxy)+patch.yxx*float3(7,12,-11);
    float2 clump=noise.sample(ss,r/32.f,level(lod-1.7f)).rg-.5f;
    float grain=0.f;
    if(aa<.18f){
        float3 grit=turnGrain(r.yxz)+clump.xyy*float3(6,-4,5);
        float2 fine=noise.sample(ss,grit/16.f,level(lod+1.f)).rg-.5f;
        grain=dot(fine,float2(.15f,.21f))*(1.f-smoothstep(.04f,.18f,aa));
    }
    float mottle=dot(wide,float2(.24f,.21f))+dot(meadow,float2(.41f,.29f))
                +dot(field,float2(.34f,.25f))+dot(patch,float2(.36f,.31f));
    float speck=dot(clump,float2(.09f,.13f))+grain;
    float3 color;
    if(lunar){
        // Dark basaltic patches with a dusting of pale crushed rock.
        color=soil+float3(.37f,.37f,.39f)*mottle+speck;
    }else{
        // Drier clearings interrupt the grass at several scales.
        float dry=smoothstep(.014f,.29f,mottle+.26f*clump.r+grain);
        color=soil+float3(.16f,.29f,.12f)*mottle+float3(.21f,.09f,.026f)*dry;
        color+=float3(.92f,1.f,.67f)*speck;
    }
    return mix(soil,max(color,0.f),1.f-smoothstep(21.f,86.f,aa));
}

// Coverage of a stripe no wider than a pixel is at most its width
// divided by the projected footprint, even on the exact centre line.
inline float stripe(float x,float radius,float width){
    return saturate(min(.5f+(radius-abs(x))/width,2.f*radius/width));
}
inline float3 launchSite(float3 soil,float2 p,float2 width,float aa){
    float d=length(p);
    if(d>260.f||aa>=24.f)return soil;
    float road=stripe(p.x,3.88f,width.x)*span1(p.y,-49.f,260.f,width.y);
    float crossway=stripe(p.y+49.f,3.88f,width.y);
    float cover=max(max(band(d,13.7f,aa),road),crossway);
    if(cover<=0.f)return soil;
    float2 joints=abs(fract(p/5.1f+.5f)-.5f)*5.1f;
    float cracks=max(stripe(joints.x,.036f,width.x),stripe(joints.y,.036f,width.y));
    float3 apron=float3(.277f,.309f,.32f)+.052f*(noise2(p*1.07f)-.5f)*(1.f-smoothstep(.24f,.92f,aa));
    apron*=1.f-.25f*cracks*(1.f-smoothstep(.39f,2.f,aa));
    apron=mix(apron,float3(.887f,.604f,.151f),.81f*stripe(d-10.67f,.19f,aa));
    float lines=stripe(abs(p.y+49.f)-3.28f,.099f,width.y);
    lines=max(lines,stripe(p.y+49.f,.094f,width.y)*stripe(repeat1(p.x,5.4f),1.44f,width.x));
    apron=mix(apron,float3(.8f,.798f,.747f),.71f*lines*(1.f-smoothstep(.7f,2.7f,aa)));
    return mix(soil,apron,cover*(1.f-smoothstep(120.f,260.f,d))*(1.f-smoothstep(3.f,12.f,aa)));
}

// A calm water plane with subpixel-filtered normal detail. The noise
// volume is already resident for clouds. All scales divide 64 m, all
// drifts repeat in 256 seconds, including across CPU origin wraps.
inline float3 waterLight(float3 pigment,float3 q,float3 p,float3 view,float3 normal,
                         float aa,float3 sun,float3x3 camera,constant float *s,
                         texture3d<float> noise,texture2d<float> sky){
    constexpr sampler waves(coord::normalized,filter::linear,mip_filter::linear,address::repeat);
    constexpr sampler mirror(coord::normalized,filter::linear,address::clamp_to_edge);
    float t=s[87];
    float lod=log2(max(aa,.0005f)*float(noise.get_width()));
    float2 drift=noise.sample(waves,q/64.f,level(lod-6.f)).rg;
    q+=drift.xyx*float3(3.f,2.f,1.f);
    float2 wide=noise.sample(waves,(q+float3(.25f,.125f,0)*t)/8.f,level(lod-3.f)).rg;
    float2 fine=noise.sample(waves,(q+float3(-.046875f,0,.078125f)*t)/2.f,level(lod-1.f)).rg;
    float2 ripples=(wide-float2(.5f,.49f))*.28f+(fine.yx-float2(.49f,.5f))*.21f;
    ripples*=1.f-smoothstep(.03f,.6f,aa);
    float foam=0.f;
    float2 nearHull=p.xz-float2(s[88],s[89]);
    if(s[90]>0.f){
        float radius=length(nearHull);
        float gap=radius-s[90];
        float fade=1.f-smoothstep(.05f,1.9f+2.f*s[91],gap);
        float distortion=.12f*(wide.x+fine.y-1.f);
        float crest=sin(13.f*(gap+distortion)-6.2831853f*t);
        ripples+=nearHull/max(radius,.01f)*fade*crest*(.045f+.18f*s[91]);
        float seam=band(gap+distortion-.045f,.052f+.07f*s[91],.07f+aa);
        foam=seam*(.31f+.55f*fine.x)+fade*s[91]*smoothstep(.78f,1.1f,crest+distortion);
    }
    float3 n=normalize(normal+float3(ripples.x,0,ripples.y));
    float3 bounce=reflect(view,n);
    bounce.y=max(.016f,bounce.y);
    float incidence=saturate(-dot(n,view));
    float fresnel=.025f+.82f*pow(1.f-incidence,5.f);
    // Project the reflected ray into the existing sky pass. Smoothly
    // switch to horizon and zenith colors outside that camera frustum.
    float3 b=transpose(camera)*bounce;
    float2 uv=(float2(s[32],s[33])+float2(b.x,-b.y)*s[34]/max(.01f,b.z))/float2(s[0],s[1]);
    float2 edge=min(uv,1.f-uv);
    float inside=smoothstep(0.f,.12f,min(edge.x,edge.y))*(1.f-smoothstep(.12f,1.8f,aa));
    float3 skylight=mix(float3(.61f,.79f,.92f),float3(.135f,.34f,.53f),sqrt(saturate(bounce.y)));
    float3 reflected=mix(skylight*skylight,sky.sample(mirror,uv,level(0.f)).rgb,inside);
    if(s[90]>0.f && dot(nearHull,nearHull)<1600.f){
        // The nearby stack occludes part of the reflected sky. Use a
        // tapered shadow in the water instead of another geometry pass.
        float along=-dot(nearHull,bounce.xz)/max(.01f,dot(bounce.xz,bounce.xz));
        float h=max(.05f,s[8]+s[21]+s[57]);
        float before=length(nearHull+along*bounce.xz);
        float width=s[90]*(1.f-.6f*saturate(along*bounce.y/max(.01f,h)));
        float softness=.15f+.19f*abs(along);
        float shade=band(before,width,softness)*smoothstep(0.f,.15f,along)
                    *(1.f-smoothstep(.65f*h,h+.1f,along*bounce.y));
        reflected*=1.f-.91f*shade;
    }
    float glint=pow(saturate(dot(bounce,sun)),512.f);
    float3 base=pigment*float3(1.4f,1.56f,1.35f)+float3(0,.035f,.035f);
    float3 sea=sqrt(mix(base*base,reflected,fresnel)+float3(.91f,.78f,.62f)*glint);
    return mix(sea,float3(.79f,.92f,.97f),saturate(foam));
}

// Positions and normals arrive in camera space, +Z forward.
struct GroundVertex {
    packed_float3 view, normal;
    float material;
    short biome;
    ushort cover;
};
struct GroundRaster {
    float4 position [[position]];
    float3 view, normal;
    float3 land;
    float2 uv;
};

vertex GroundRaster terrainVertex(uint vid [[vertex_id]],uint tile [[instance_id]],
                                   device const GroundVertex *vertices [[buffer(0)]],
                                   constant float *s [[buffer(2)]]) {
    GroundVertex src=vertices[81*tile+vid];
    float3 v=src.view;
    float3 lens=readAxis(s,s[2]>1.5f?16:32);
    float2 size=float2(s[0],s[1]);
    float2 center=lens.xy/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(center*v.z+v.xy*(2*lens.z)/size,.1f,v.z);
    return {clip,v,src.normal,float3(src.material,float(src.biome)/32767.f,float(src.cover)/65535.f),clip.xy*float2(.5f,-.5f)+.5f*v.z};
}

fragment float4 terrainFragment(GroundRaster in [[stage_in]],constant float *s [[buffer(0)]],
                                 texture2d<float> sky [[texture(0)]],texture2d<float> clouds [[texture(1)]],
                                 texture3d<float> noise [[texture(2)]]){
    bool lunar=in.land.y<-.5f;
    bool map=s[2]>1.5f;
    bool primary=!map && lunar==(s[10]>.5f);
    float3x3 basis=map?chartBasis(s):float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23));
    float3 delta=basis*in.view;
    float distance=length(delta);
    float3 ray=delta/distance;
    float3 sun=map?chartSun():readAxis(s,39);
    float3 normal=normalize(basis*in.normal);
    float3 vale=map?readAxis(s,8):(s[10]>.5f?readAxis(s,35):-float3(s[20],s[21]+s[8]+s[9],s[22]));
    float lit=dot(normal,sun);
    float value=in.land.x;
    float biome=in.land.y;
    float ice=smoothstep(.865f,.957f,biome);
    float3 soil;
    if(lunar){
        soil=float3(.464f,.472f,.498f)*(.45f+value);
    }else{
        float3 sea=mix(float3(.023f,.103f,.221f),float3(.077f,.389f,.458f),smoothstep(-350.f,0.f,value));
        float glint=pow(saturate(dot(reflect(ray,normal),sun)),96.f);
        sea+=float3(.64f,.64f,.55f)*glint*saturate(3.f*lit);
        // Regional rainfall divides the dry belt from grass and forest.
        // Latitude and elevation control the tree line and snow cover.
        float3 land=mix(float3(.803f,.622f,.376f),float3(.602f,.567f,.243f),smoothstep(.05f,.16f,biome));
        land=mix(land,float3(.231f,.419f,.17f),smoothstep(.23f,.38f,biome));
        land=mix(land,float3(.104f,.282f,.151f),smoothstep(.42f,.56f,biome));
        land=mix(land,float3(.474f,.447f,.328f),smoothstep(.665f,.778f,biome));
        // Filtered crown cover stays in the terrain as the last sprites fade.
        float3 leaves=mix(float3(.37f,.39f,.133f),float3(.078f,.211f,.113f),smoothstep(.2f,.53f,biome));
        land=mix(land,leaves,in.land.z*.88f);
        land=mix(land,float3(.422f,.392f,.346f),smoothstep(630.f,1320.f,value));
        float coast=max(1.f,fwidth(value));
        float beach=1.f-smoothstep(0.f,31.f,value);
        land=mix(land,float3(.73f,.66f,.47f),beach*saturate(34.f/coast));
        soil=mix(sea,land,saturate(.5f+value/coast));
        soil=mix(soil,float3(.82f,.905f,.97f),max(ice,smoothstep(1330.f,1650.f,value)));
    }
    float2 spin=lunar?float2(s[54],s[55]):float2(s[52],s[53]);
    float3 offset=bodyAxes(flightBasis(s)*delta,spin);
    float3 fixed=readAxis(s,84)+offset;
    // Use the pixel footprint before wrapping, clipping or branching.
    float aa=max(.0001f,max(length(dfdx(delta)),length(dfdy(delta))));
    float2 width=max(.0001f,fwidth(offset.xz));
    if(!map && distance<250000.f && aa<86.f && (lunar||value>0.f)){
        // Recover just the integer block of the camera from the full
        // position. Fine grain still uses the precise CPU-reduced origin.
        float3 eye=primary?readAxis(s,20)+float3(0,s[8]+s[9],0):-readAxis(s,35);
        float3 block=round((bodyAxes(flightBasis(s)*eye,spin)-readAxis(s,84))/512.f);
        soil=detail(soil,fixed,block,aa,lunar,noise);
        if(!lunar && primary){
            float3 pad=offset-bodyAxes(flightBasis(s)*readAxis(s,71),spin);
            if(abs(pad.y)<100.f)soil=launchSite(soil,pad.xz,width,aa);
        }
    }
    if(primary){
        float3 eye=readAxis(s,20);
        float height=max(s[8],s[12]);
        if(!lunar && value<0.f && height<2500.f){
            float3 horizon=mix(soil,float3(.55f,.72f,.84f),1.f-smoothstep(.01f,.28f,-dot(ray,normal)));
            float3 sea=aa<2.f?waterLight(soil,fixed,eye+delta,ray,normal,aa,sun,basis,s,noise,sky):
                               horizon;
            sea=mix(sea,horizon,smoothstep(.56f,2.f,aa));
            float fade=1.f-smoothstep(1200.f,2500.f,height);
            soil=mix(soil,sea,fade*(1.f-ice)*smoothstep(0.f,1.f,-value));
        }
        // Leave the deck and its recessed exhaust trench to the vehicle mesh.
        if(!lunar && length(readAxis(s,71)+eye)<260.f && length(delta-readAxis(s,71))<4.99f)discard_fragment();
        if(s[13]<124.f)soil*=1.f-stackShadow(eye.xz+delta.xz,eye,sun,s[13],s)*(!lunar&&value<0.f?.55f:1.f);
    }
    if(lunar){
        // Soft fill keeps relief legible on the dark side during approach.
        float fill=1.f-smoothstep(1000.f,45000.f,distance);
        float slope=dot(normal,normalize(float3(-.7f,.54f,.45f)));
        soil*=.32f+.93f*saturate(lit)+fill*(.27f+.27f*slope);
    }else{
        soil*=.22f+.95f*sqrt(saturate(lit));
    }
    if(!lunar||length(vale)<distance){
        SkyLight air=sampleSky(in.uv/in.view.z,sky,clouds,distance);
        soil=throughAir(soil,air);
    }
    return float4(soil,1);
}
