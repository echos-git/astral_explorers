#include <metal_stdlib>
using namespace metal;

// The camera and vehicle share the same local axes. Contact uses the simulation's reference spheres.
inline float hash2(float2 p){
    float3 q=fract(p.xyx*float3(.1031f,.1030f,.0973f));
    q+=dot(q,q.yzx+33.33f);
    return fract((q.x+q.y)*q.z);
}
inline float noise2(float2 p){
    float2 i=floor(p),f=fract(p); f=f*f*(3.f-2.f*f);
    return mix(mix(hash2(i),hash2(i+float2(1,0)),f.x),mix(hash2(i+float2(0,1)),hash2(i+1.f),f.x),f.y);
}
inline float fbm(float2 p){
    float k=.535f,v=0.f;
    for(int i=0;i<5;++i){v+=k*noise2(p); p=float2(1.63f*p.x+1.23f*p.y,1.63f*p.y-1.23f*p.x)+12.48f;k*=.47f;}
    return v;
}
inline float band(float x,float r,float aa){return saturate(.5f+(r-abs(x))/aa);}
inline float repeat1(float x,float l){return l*(fract(x/l+.5f)-.5f);}
inline float glow(float2 p,float2 h){float2 d=p/h;return 1.f/(1.f+dot(d,d));}
inline float span1(float x,float a,float b,float aa){return saturate(.5f+(x-a)/aa)*saturate(.5f+(b-x)/aa);}
inline float3 lamp(float2 p,float r){
    return float3(1.f,.63f,.28f)*.22f*glow(p,float2(14,7)*r)
         + float3(.90f,.82f,.63f)*glow(p,float2(7,1.6f)*r);
}
inline float3 truss(float3 c,float2 p,float w,float period,float aa){
    float u=abs(p.x),k=abs(repeat1(p.y,period)),br=(k*4.f/period-1.f)*w;
    float3 dark=float3(.034f,.052f,.073f),edge=float3(.26f,.32f,.36f);
    float brace=min(abs(p.x-br),abs(p.x+br));
    c=mix(c,dark,band(u,w,aa)*band(brace,w*.15f,aa));
    c=mix(c,edge,.39f*band(u,w,aa)*band(brace-w*.09f,w*.028f,aa));
    c=mix(c,dark,band(u,w,aa)*band(k,w*.095f,aa));
    c=mix(c,dark,band(u-w,w*.19f,aa));
    c=mix(c,edge,band(u-.88f*w,w*.035f,aa));
    return mix(c,edge*.45f,band(u-1.12f*w,w*.024f,aa));
}
inline float3 stars(float2 p,float brightness){
    float t=noise2(float2(p.x*.0027f,(p.y+.47f*p.x)*.006f)+5.f);
    float3 c=float3(.015f,.026f,.055f)+float3(.042f,.064f,.087f)*t*t;
    for(int i=0;i<3;i++){
        float n=10.f+float(i)*21.f;
        float2 cell=floor(p/n),q=fract(p/n)-.5f;
        float a=hash2(cell+float(i)*87.f);
        float2 d=(q-.74f*(float2(hash2(cell+14.f),hash2(cell-4.f))-.5f))*n;
        float r=.31f+.27f*float(i),dist=dot(d,d);
        float intensity=(.17f+.27f*float(i))*smoothstep(.74f,1.f,a);
        c+=mix(float3(.63f,.8f,1.f),float3(1,.88f,.71f),hash2(cell+47.f))*brightness*intensity*(exp2(-dist/(r*r))+.11f*exp2(-dist*.14f));
    }
    return c;
}

// Distances to the three far faces of an axis-aligned box. The inner
// service gantry is open, so a camera outside it sees through the near side.
inline float3 farFaces(float3 eye,float3 dir,float3 lo,float3 hi){
    bool3 positive=dir>=0.f;
    return (select(eye-lo,hi-eye,positive))/max(abs(dir),float3(.000001f));
}

float3 bayFloor(float2 p,float aa,float angle){
    float3 gold=float3(.85f,.554f,.137f);
    float x=abs(p.x),z=p.y;
    float d=length(p);
    float2 joints=abs(fract(p/4.f+.5f)-.5f)*4.f;
    float3 c=mix(float3(.11f,.146f,.18f),float3(.32f,.38f,.417f),smoothstep(1.f,43.f,d));
    c+=.056f*(noise2(p*float2(2.f,.7f))-.5f)+.023f*hash2(floor(p/4.f));
    c*=1.f-.31f*band(min(joints.x,joints.y),.038f,aa);
    c+=.054f*band(min(joints.x,joints.y)-.066f,.02f,aa);
    // Recessed bogie tracks leading to the shutter, with reflective paint.
    c-=.081f*band(x-8.1f,.39f,aa);
    c+=.128f*band(abs(x-8.1f)-.33f,.052f,aa);
    c=mix(c,gold*.75f,band(x-7.1f,.105f,aa));
    c=mix(c,gold*.74f,band(x-9.8f,.5f,aa)*band(repeat1(z+x,1.27f),.27f,aa));
    c+=float3(.109f,.069f,.027f)*glow(float2(x-12.f,repeat1(z,21.f)),float2(.42f,6.f));
    c+=float3(.129f,.164f,.18f)*glow(float2(x-4.3f,z+26.f),float2(2.62f,18.f))*(1.f-angle);
    c=mix(c,gold*.72f,band(d-5.83f,.065f,aa));
    float2 footing=abs(p)-float2(12.47f,15.5f);
    float shade=glow(footing,float2(3.72f,1.97f))+glow(footing.yx,float2(3.72f,1.97f));
    c*=1.f-.75f*glow(p,float2(4.74f,3.57f))-.42f*shade;
    return c;
}

float3 bayWall(float2 p,float aa,bool shutter){
    const float3 iron=float3(.065f,.09f,.117f),steel=float3(.24f,.301f,.34f);
    const float3 sky=float3(.7f,.824f,.9f),gold=float3(.85f,.554f,.137f);
    float u=abs(p.x),v=p.y;
    float3 c=iron*(1.62f+.081f*sin(9.3f*u));
    c*=1.f-.34f*band(repeat1(v,5.f),.18f,aa);
    if(shutter && u<29.f && v<23.f){
        float rib=repeat1(v,2.84f);
        c=mix(float3(.097f,.142f,.175f),float3(.273f,.327f,.363f),saturate(.83f+.009f*v-u*.029f));
        c*=.975f+.02f*sin(v*11.f)+.066f*hash2(floor(p/float2(6.f,2.84f)));
        c-=band(rib,.073f,aa)*.064f+band(repeat1(u,6.f),.041f,aa)*.036f;
        c+=band(rib+.129f,.036f,aa)*.048f;
        c*=1.f-.26f*band(u,.32f,aa)-.2f*smoothstep(24.f,29.f,u);
        c=mix(c,steel,band(u-28.f,.2f,aa));
        c=mix(c,gold*.71f,band(u-28.44f,.096f,aa));
    }else{
        float lights=shutter?24.f:18.f;
        float frame=span1(v,lights,30.5f,aa)*(1.f-band(repeat1(u,2.72f),.137f,aa))
                    *(1.f-band(repeat1(v-24.f,2.27f),.088f,aa));
        c=mix(c,sky*(.6f+.31f*hash2(floor(p/float2(2.72f,2.27f)))),frame);
        c+=sky*.135f*glow(float2(u-12.f,v-26.f),float2(22,6));
        c+=.069f*band(repeat1(u,.58f),.058f,aa)*(1.f-frame);
        float column=repeat1(u-32.f,12.f);
        float cat=repeat1(v-3.2f,6.67f);
        if(!shutter||u>=29.f){
            c=truss(c,float2(column,v),1.13f,6.2f,aa);
            c=mix(c,iron*.57f,band(cat,.37f,aa));
            c=mix(c,gold*.69f,max(band(cat-1.49f,.067f,aa),band(repeat1(u,1.71f),.059f,aa)*span1(cat,.3f,1.51f,aa)));
        }
    }
    c=mix(c,iron*.83f,band(v-23.28f,.72f,aa));
    c+=steel*.45f*band(v-23.94f,.094f,aa);
    c+=lamp(float2(repeat1(p.x-8.4f,16.8f),v-23.16f),.076f);
    float beam=p.x+.52f*v+9.f;
    float shafts=.17f*band(beam,4.5f,5.f)+.097f*band(beam-8.8f,2.f,4.f)+.065f*band(beam+10.f,3.1f,4.f);
    c+=sky*shafts*smoothstep(1.f,26.f,v)*(1.f-smoothstep(31.f,46.f,v))*(.73f+.27f*noise2(float2(beam*.37f,2.f)));
    return c;
}

float3 serviceGantry(float3 c,float2 p,float aa,float beamHeight){
    const float3 iron=float3(.065f,.09f,.117f),steel=float3(.24f,.301f,.34f);
    const float3 gold=float3(.95f,.62f,.13f);
    float x=abs(p.x),y=p.y;
    if(x>8.51f){
        float rise=y-2.7f-(p.x<0.f?2.21f:0.f);
        float tier=repeat1(rise,6.5f);
        c=mix(c,iron*.39f,band(repeat1(x-9.7f,.4f),.037f,aa)*span1(x,9.54f,11.f,aa));
        c=mix(c,steel*.81f,band(x-10.49f,.13f,aa));
        c+=.18f*band(x-10.39f,.026f,aa);
        c=truss(c,float2(x-12.16f,y),1.29f,6.35f,aa);
        c=mix(c,iron*.48f,band(x-14.f,.39f,aa));
        c=mix(c,steel*.88f,band(abs(x-14.f)-.32f,.057f,aa));
        c+=.147f*band(repeat1(y,.34f),.04f,aa)*band(x-14.f,.31f,aa);
        c=mix(c,gold*.87f,band(x-10.77f,.041f,aa));
        float rail=max(band(tier-1.33f,.036f,aa),band(tier-.91f,.027f,aa));
        rail=max(rail,band(repeat1(x-8.84f,.94f),.041f,aa)*span1(tier,.29f,1.35f,aa));
        c=mix(c,gold*.96f,rail*span1(x,8.81f,15.5f,aa));
        c=mix(c,iron*.55f,band(tier,.36f,aa)*span1(x,8.69f,15.5f,aa));
        c=mix(c,steel,band(tier-.29f,.047f,aa)*span1(x,8.68f,15.5f,aa));
        c=mix(c,gold,band(tier,.2f,aa)*band(x-9.7f,1.01f,aa)*band(repeat1(x-tier,.49f),.121f,aa));
        // A single task light under alternate landings.
        c+=lamp(float2(x-11.34f,repeat1(rise+.377f,13.f)),.053f);
        c=mix(c,iron*.64f,span1(y,0.f,.84f,aa)*band(x-12.47f,2.18f,aa));
        c=mix(c,gold*.81f,band(y-.59f,.168f,aa)*band(x-12.47f,2.01f,aa)*band(repeat1(x+y,.76f),.19f,aa));
    }
    c=truss(c,float2(y-beamHeight,p.x),.91f,4.75f,aa);
    return c;
}

float3 hangar(float3 eye,float3 dir,float pixel,float length){
    // Align the access towers with the roll-out rails.
    float2 right=float2(.961055f,-.276356f),back=float2(-right.y,right.x);
    eye.xz=float2(dot(eye.xz,right),dot(eye.xz,back));
    dir.xz=float2(dot(dir.xz,right),dot(dir.xz,back));
    float roof=max(46.f,length+17.f);
    float3 hi=float3(68.f,roof,76.f);
    float3 walls=farFaces(eye,dir,float3(-hi.x,0,-hi.z),hi);
    float depth=min(walls.x,min(walls.z,walls.y));
    float3 point=eye+dir*depth;
    float3 c;
    if(depth==walls.y){
        float aa=depth*pixel/max(.097f,abs(dir.y));
        if(dir.y<0.f){
            c=bayFloor(point.xz,aa,-dir.y);
        }else{
            float u=point.x,z=point.z;
            c=float3(.112f,.16f,.21f)-.048f*band(repeat1(u,1.4f),.18f,aa);
            float slots=band(repeat1(u-8.f,19.f),5.3f,aa)*(1.f-band(repeat1(z,3.f),.21f,aa))*(1.f-band(repeat1(u,2.f),.14f,aa));
            c=mix(c,float3(.64f,.77f,.85f)*(u<0.f?.9f:.63f),slots);
            c=truss(c,float2(repeat1(z,8.f),u),1.26f,6.5f,aa);
        }
    }else{
        bool shutter=depth==walls.z;
        float aa=depth*pixel/max(.126f,abs(shutter?dir.z:dir.x));
        c=bayWall(float2(shutter?point.x:point.z,point.y),aa,shutter);
    }
    c+=.036f*(noise2((point.xz+point.y)*.21f)-.5f)+.023f*(noise2((point.xz-point.y)*1.23f)-.5f);
    float3 gantry=farFaces(eye,dir,float3(-15.5f,0,-15.5f),float3(15.5f,roof,15.5f));
    float t=min(gantry.x,gantry.z);
    if(t>0.f&&t<depth){
        float3 hit=eye+t*dir;
        bool end=t==gantry.z;
        float u=end?hit.x:hit.z;
        if(abs(u)<=15.5f){
            float aa=t*pixel/max(.095f,abs(end?dir.z:dir.x));
            c=serviceGantry(c,float2(u,hit.y),aa,max(length+4.7f,22.8f));
        }
    }
    return c;
}

// Exact perspective on the same spherical surfaces used for contact. The
// tangent test uses the signed angle to the limb, linearized over one pixel.
// Supply squared distance minus squared radius in factored form near ground.
// This avoids subtracting two ~3.6e11 values to recover the last few metres.
struct SphereRay {
    float edge;
    float t;
};
inline SphereRay intersectSphere(float3 eye,float3 ray,float radius,float clearance){
    float approach=-dot(eye,ray);
    float edge=(sqrt(clearance)-approach)/radius;
    float root=sqrt(max(0.f,approach*approach-clearance));
    return {edge,clearance/max(.001f,approach+root)};
}

// Terrain is stationary in body coordinates. The stars stay inertial.
inline float3 bodyAxes(float3 n,float2 spin){
    return float3(n.x*spin.y-n.y*spin.x,n.y*spin.y+n.x*spin.x,n.z);
}
inline float crater(float2 uv,float blur){
    float2 cell=floor(uv);
    float2 q=fract(uv)-.5f-.36f*(float2(hash2(cell+3.f),hash2(cell-9.f))-.5f);
    float radius=.058f+.237f*hash2(cell);
    float d=length(q);
    return (.49f*q.x-.17f*q.y+.047f)*band(d-radius,.039f,blur+.025f)
             -.077f*band(d,radius-.027f,blur+.038f);
}
// Interpolate adjacent slices of value noise in the rotating body frame.
// A single projected texture stretches continents into streaks at the fold.
inline float globeNoise(float3 p){
    float k=.56f,v=0.f;
    for(int i=0;i<4;++i){
        float2 shift=float2(17.f,43.f);
        float2 xy=p.xy+floor(p.z)*shift;
        v+=k*mix(noise2(xy),noise2(xy+shift),smoothstep(0.f,1.f,fract(p.z)));
        p=float3(1.63f*p.y+1.23f*p.z,1.63f*p.z-1.23f*p.y,2.04f*p.x)+11.1f;
        k*=.47f;
    }
    return v;
}
inline float3 surfaceColor(float3 n,float3 normal,float3 ray,float3 sun,bool lunar){
    float d=globeNoise(n*3.58f);
    float lit=dot(normal,sun);
    float light=.201f+.966f*sqrt(saturate(lit));
    if(lunar){
        float3 rock=float3(.417f,.453f,.492f)*(.446f+d);
        float3 w=n*n;
        float3 pits=float3(crater(n.yz*12.f,.01f),crater(n.zx*12.f,.01f),crater(n.xy*12.f,.01f));
        rock+=dot(w,pits);
        return rock*light;
    }
    float fine=globeNoise(n*38.f);
    float land=smoothstep(.518f,.539f,d+.23f*(fine-.5f)+.32f*smoothstep(.98f,.999f,n.y));
    float3 ocean=float3(.024f,.115f,.25f)+float3(.035f,.084f,.106f)*d;
    float shine=saturate(dot(reflect(ray,normal),sun));
    ocean+=float3(.69f,.67f,.58f)*pow(shine,89.f)*saturate(3.f*lit);
    float3 continent=mix(float3(.121f,.339f,.223f),float3(.583f,.472f,.308f),smoothstep(.534f,.764f,d))+.136f*(fine-.5f);
    float3 c=mix(ocean,continent,land);
    float clouds=.8f*globeNoise(n*float3(13.f,13.f,23.f)+1.6f*d)+.2f*fine;
    float white=max(smoothstep(.531f,.692f,clouds),smoothstep(.96f,.99f,abs(n.z)+.18f*(fine-.5f)));
    c=mix(c,float3(.889f,.923f,.972f),white)*light;
    float limb=1.f-saturate(-dot(normal,ray));
    float daylight=smoothstep(-.39f,.49f,lit);
    return mix(c,float3(.31f,.601f,.94f),(.084f+.676f*daylight)*limb*limb*limb);
}

// Coarse atmospheric shading and a single analytic cloud layer. No terrain
// displacement or atmospheric ray marching is needed in the fragment shader.
inline float3 skyColor(float3 space,float3 ray,float3 center,float radius,float clearance,
                       float altitude,float3 sun,float3x3 basis,float2 spin){
    float sunlit=.099f+.92f*smoothstep(-.18f,.32f,sun.y);
    float grad=exp2(-max(0.f,ray.y+sqrt(clearance)/(radius+altitude))*6.7f);
    float3 c=mix(float3(.071f,.251f,.53f),float3(.752f,.854f,.907f),grad);
    c+=float3(.74f,.397f,.19f)*pow(saturate(dot(ray,sun)),13.f);
    if(altitude<3700.f && ray.y>.006f){
        float layer=3700.f*(2.f*radius+3700.f)-clearance;
        float b=dot(center,ray);
        float t=layer/(max(.1f,b+sqrt(max(0.f,b*b+layer))));
        float3 at=bodyAxes(basis*(center+t*ray),spin);
        float density=fbm(at.xz*float2(.00037f,.00054f)+at.y*.00012f+float2(17,31));
        float mask=smoothstep(.49f,.667f,density)*smoothstep(.008f,.133f,ray.y)
                   *(1.f-smoothstep(2600.f,3700.f,altitude));
        float3 cloud=mix(float3(.68f,.754f,.829f),float3(1.f,.98f,.913f),smoothstep(.36f,.706f,density));
        c=mix(c,cloud,.855f*mask);
    }
    return mix(c*sunlit,space,smoothstep(1000.f,39300.f,altitude));
}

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

inline float3 groundColor(float3 n,float3 normal,float3 ray,float3 sun,float3 eye,float t,
                          float radius,float altitude,float pixel,bool lunar,constant float* s){
    float2 p=radius*float2(atan2(n.x,n.y),asin(clamp(n.z,-1.f,1.f)));
    float aa=t*pixel/max(.13f,-dot(normal,ray));
    float3 soil=lunar?float3(.319f,.348f,.407f):float3(.157f,.274f,.193f);
    soil+=(fbm(p*.007f)-.5f)*.179f;
    if(aa<3.f)soil+=.072f*(noise2(.39f*p)-.5f)*(1.f-smoothstep(.42f,3.f,aa));
    if(aa<.36f)soil+=.082f*(noise2(2.7f*p)-.5f)*(1.f-smoothstep(.074f,.36f,aa));
    if(lunar){
        soil+=crater(p/289.f,aa/289.f)+crater(p/70.f,aa/70.f);
        if(aa<2.f)soil+=crater(p/15.f,aa/15.f);
    }else{
        // The concrete apron is centered at the rotating launch site.
        float d=length(p);
        if(d<1300.f){
            float2 joints=abs(fract(p/5.1f+.5f)-.5f)*5.1f;
            float3 apron=float3(.277f,.309f,.32f)+.052f*(noise2(p*1.07f)-.5f);
            apron*=1.f-.31f*band(min(joints.x,joints.y),.048f,aa);
            apron=mix(apron,float3(.887f,.604f,.151f),.81f*band(d-10.67f,.19f,aa));
            float road=band(p.x,3.88f,aa)*span1(p.y,-49.f,1287.f,aa);
            float crossway=band(p.y+49.f,3.88f,aa);
            float lines=band(abs(p.y+49.f)-3.28f,.099f,aa);
            lines=max(lines,band(p.y+49.f,.094f,aa)*band(repeat1(p.x,5.4f),1.44f,aa));
            apron=mix(apron,float3(.8f,.798f,.747f),.71f*lines);
            soil=mix(soil,apron,max(max(band(d,13.7f,aa),road),crossway));
        }
        float haze=smoothstep(126.f,4800.f,t)*(1.f-.53f*smoothstep(1200.f,7300.f,altitude));
        soil=mix(soil,float3(.563f,.718f,.786f),.94f*haze);
    }
    if(altitude<124.f)soil*=1.f-stackShadow(eye.xz+ray.xz*t,eye,sun,altitude,s);
    return soil*((lunar?.544f:.354f)+.787f*sqrt(saturate(dot(normal,sun))));
}

// Distant relief fades out well before orbital altitudes. Each layer samples
// body-fixed coordinates on its own ring, so rotating the camera has parallax.
float3 ridges(float3 c,float3 worldEye,float3 worldRay,float altitude,float pitch,float pixel,bool lunar,float sunY){
    float fade=1.f-smoothstep(320.f,2600.f,altitude);
    for(int i=0;i<3;++i){
        float k=float(i),dist=10700.f-4120.f*k;
        float base=-altitude/dist;
        float scale=(1.f-.314f*k)*(lunar?.61f:1.f);
        if(pitch<=base-.032f||pitch>base+.316f*scale+pixel)continue;
        float2 samplePos=(worldEye+worldRay*dist).xz;
        float2 uv=samplePos*(3.7f+k*.96f)/dist;
        float n=fbm(uv);
        float ridge=(.047f+.266f*n)*scale;
        float coverage=smoothstep(-pixel,pixel,base+ridge-pitch)
                      *smoothstep(-.032f,.012f,pitch-base);
        float3 rock=lunar?mix(float3(.401f,.43f,.479f),float3(.188f,.204f,.23f),k*.48f)
                         :mix(float3(.457f,.608f,.709f),float3(.098f,.219f,.23f),k*.49f);
        float detail=noise2(uv*12.f+pitch*float2(64.f,-29.f));
        rock+=.095f*(detail-.43f)+.151f*(n-.46f)+.14f*smoothstep(0.f,.1f,base+ridge-pitch);
        c=mix(c,rock*((lunar?.477f:.28f)+.687f*smoothstep(-.23f,.44f,sunY)),coverage*fade);
    }
    return c;
}

inline float3 limbGlow(float edge,float clearance,float3 center,float3 dir,float3 sun){
    float thickness=abs(edge)*sqrt(clearance);
    if(thickness>104000.f)return float3(0);
    float3 tangent=center-dot(center,dir)*dir;
    float light=smoothstep(-.27f,.41f,dot(sun,tangent)*rsqrt(max(1.f,dot(tangent,tangent))));
    // A thin line of night airglow keeps the horizon visible in shadow.
    float scatter=(.175f+.395f*light)*exp2(-thickness/4300.f)+.173f*light*exp2(-thickness/17500.f);
    return float3(.213f,.504f,.87f)*scatter;
}

float3 flightSky(float3 eye,float3 dir,float pixel,constant float* s){
    float radius=s[9], height=s[12];
    bool lunar=s[10]>.5f;
    float3 sun=float3(s[39],s[40],s[41]);
    float3x3 basis=float3x3(float3(s[43],s[44],s[45]),float3(s[46],s[47],s[48]),float3(s[49],s[50],s[51]));
    float2 valeSpin=float2(s[52],s[53]),luneSpin=float2(s[54],s[55]);
    float2 spin=lunar?luneSpin:valeSpin;
    float3 center=float3(eye.x,radius+s[8]+eye.y,eye.z);
    float clearance=height*(2.f*radius+height);
    SphereRay local=intersectSphere(center,dir,radius,clearance);
    float3 farCenter=-float3(s[35],s[36],s[37]);
    float farRadius=s[38];
    float farClearance=max(0.f,dot(farCenter,farCenter)-farRadius*farRadius);
    SphereRay other=intersectSphere(farCenter,dir,farRadius,farClearance);
    bool foreground=other.edge<pixel && other.t<local.t;
    float3 background=float3(0);
    if(local.edge>-pixel){
        if(lunar||height>16200.f){
            float3 view=basis*dir;
            float2 dome=view.xy*rsqrt(1.f+abs(view.z));
            float intensity=lunar?1.28f:1.28f*smoothstep(16200.f,37100.f,height);
            background=stars(dome*1360.f+copysign(1521.f,view.z),intensity);
        }
        if(!lunar&&height<39300.f)
            background=skyColor(background,dir,center,radius,clearance,height,sun,basis,spin);
        float d=length(dir-sun);
        background+=float3(1.f,.929f,.718f)*(.31f/(1.f+501.f*d*d)+1.f-smoothstep(.015f-pixel,.015f+pixel,d));
    }
    if(other.edge<pixel){
        float3 normal=normalize(farCenter+dir*other.t);
        float3 n=bodyAxes(basis*normal,lunar?valeSpin:luneSpin);
        float3 paint=surfaceColor(n,normal,dir,sun,!lunar);
        if(!lunar)paint=mix(.661f*background+.56f*paint,paint,smoothstep(0.f,42000.f,height));
        background=mix(background,paint,1.f-smoothstep(-pixel,pixel,other.edge));
    }
    if(lunar)background+=limbGlow(other.edge,farClearance,farCenter,dir,sun);
    if(local.edge<pixel&&!foreground){
        float3 normal=normalize(center+dir*local.t);
        float3 n=bodyAxes(basis*normal,spin);
        float blend=smoothstep(2700.f,16600.f,height);
        float3 land=float3(0);
        if(blend<1.f)land=groundColor(n,normal,dir,sun,eye,local.t,radius,s[8],pixel,lunar,s);
        if(blend>0.f)land=mix(land,surfaceColor(n,normal,dir,sun,lunar),blend);
        background=mix(background,land,1.f-smoothstep(-pixel,pixel,local.edge));
    }
    if(!lunar&&!foreground&&height>4100.f)
        background+=limbGlow(local.edge,clearance,center,dir,sun)*smoothstep(4100.f,28400.f,height);
    if(height<2600.f&&dir.y>-.217f&&dir.y<.314f)
        background=ridges(background,bodyAxes(basis*center,spin),bodyAxes(basis*dir,spin),height,dir.y,pixel,lunar,sun.y);
    return background;
}
// The chart supplies camera-relative centers in metres (+Z forward). A
// cross product retains the small apparent radii at high zoom-out, where
// subtracting two squared distances would wipe out the limb.
inline SphereRay chartSphere(float4 sphere,float3 ray){
    float range=length(sphere.xyz),radius=sphere.w;
    float along=dot(ray,sphere.xyz);
    if(range<=radius||along<=0.f)return {1.f,0.f};
    float side=length(cross(ray,sphere.xyz));
    float clearance=(range-radius)*(range+radius);
    // Signed sine of the angle to the limb. One pixel of feathering works
    // both near the surface and when the entire disc is a few pixels wide.
    float edge=(side*sqrt(clearance)-along*radius)/(range*range);
    float root=sqrt(max(0.f,(radius-side)*(radius+side)));
    return {edge,clearance/(along+root)};
}

inline float3 chartSky(float2 p,float pixelSize,constant float* s){
    float3 view=float3(p.x-s[16],s[17]-p.y,s[18]);
    float invLength=rsqrt(dot(view,view));
    float3 ray=view*invLength;
    float pixel=pixelSize*invLength;
    float4 vale=float4(s[8],s[9],s[10],s[11]);
    float4 lune=float4(s[12],s[13],s[14],s[15]);
    SphereRay a=chartSphere(vale,ray),b=chartSphere(lune,ray);
    float3 paintSum=float3(0.f);
    float remaining=1.f;
    float3x3 basis=float3x3(float3(s[19],s[20],s[21]),float3(s[22],s[23],s[24]),
                             float3(s[25],s[26],s[27]));
    float3 sun=normalize(float3(-.62f,.72f,.39f));
    float3 direction=basis*ray;
    // Composite front to back. Opaque pixels skip the farther sphere and stars.
    for(int i=0;i<2;++i){
        bool lunar=(b.t<a.t)==(i==0);
        SphereRay hit=lunar?b:a;
        float4 sphere=lunar?lune:vale;
        // A subpixel sphere is represented by the CPU's chart symbol.
        // Avoid reconstructing a normal from two nearly equal distant points.
        float range=length(sphere.xyz);
        if(sphere.w<range*pixel)continue;
        if(!lunar&&range>sphere.w){
            float clearance=(range-sphere.w)*(range+sphere.w);
            paintSum+=remaining*limbGlow(hit.edge,clearance,-(basis*sphere.xyz),direction,sun);
        }
        if(hit.edge>=pixel)continue;
        float3 normal=normalize(ray*hit.t-sphere.xyz);
        float3 world=basis*normal;
        float angle=lunar?s[29]:s[28];
        float3 n=bodyAxes(world,float2(sin(angle),cos(angle)));
        float3 paint=surfaceColor(n,world,direction,sun,lunar);
        // Orbiting a low-altitude target can take the eye through the ground.
        // Fade the near surface before crossing it and omit back faces.
        float coverage=1.f-smoothstep(-pixel,pixel,hit.edge);
        coverage*=smoothstep(0.f,.003f*sphere.w,length(sphere.xyz)-sphere.w);
        paintSum+=paint*(remaining*coverage);
        remaining*=1.f-coverage;
        if(remaining<=0.f)return paintSum;
    }
    // Rotate the inertial star field with the chart, keeping point sources
    // small even when the chart lens magnifies a local feature.
    float3 sky=basis*normalize(float3(view.xy,min(view.z,.9f*s[1])));
    float2 dome=sky.xy*rsqrt(1.f+abs(sky.z));
    return paintSum+remaining*stars(dome*1360.f+copysign(1521.f,sky.z),1.08f);
}

float3 scenery(float2 p,constant float* s){
   float2 size=max(float2(s[5],s[6]),float2(1));
   float2 uv=(p-float2(s[3],s[4]))/size;
   float aa=max(.00025f,abs(dfdy(uv.y)));
   if(any(uv<0.f)||any(uv>1.f))return float3(.043f,.056f,.072f);
   if(s[2]<1.5f){
       float3 eye=float3(s[20],s[21],s[22]);
       float3 forward=float3(s[23],s[24],s[25]);
       float3 right=float3(s[26],s[27],s[28]),up=float3(s[29],s[30],s[31]);
       float3 dir=normalize(forward+(right*(p.x-s[32])+up*(s[33]-p.y))/s[34]);
       float pixel=aa*size.y/s[34];
       if(s[2]<.5f)return saturate(hangar(eye,dir,pixel,s[42]));
       return saturate(flightSky(eye,dir,pixel,s));
   }
   return chartSky(p,aa*size.y,s);
}
