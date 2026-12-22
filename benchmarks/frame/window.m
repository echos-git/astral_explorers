// T08. Exercise the manual Metal presentation loop in a small, temporary
// window. All checks of AppKit state run on the main thread.
#import "../../native/host.m"

static void require(BOOL ok,const char *where){
    if(!ok){fprintf(stderr,"Window test failed at %s\n",where);exit(1);}
}

static bool sampleFrame(void *ctx,const Input *input,Packet *out,const float *adv){
    if(input->focusLost)return true;
    float *s=out->scene;
    s[0]=input->w;s[1]=input->h;s[2]=1;
    s[8]=s[12]=s[13]=12000;s[9]=600000;
    s[25]=s[26]=s[30]=s[40]=s[43]=s[47]=s[51]=s[53]=s[55]=1;
    s[32]=s[0]/2;s[33]=s[1]/2;s[34]=s[1];s[35]=12000000;
    return true;
}

@interface Probe : Renderer {
@public
    NSUInteger submissions,shown;
    CGSize expected;
    BOOL ready;
}
@end

@implementation Probe
-(BOOL)render:(MTLRenderPassDescriptor*)pass drawable:(id<CAMetalDrawable>)drawable
       queued:(id<MTLCommandBuffer>*)queued {
    id<MTLTexture> output=drawable.texture;
    id<MTLTexture> color=pass.colorAttachments[0].texture,depth=pass.depthAttachment.texture;
    require(output && output.width==color.width && output.height==color.height &&
            depth.width==color.width && depth.height==color.height,"attachment dimensions");
    CGSize size=CGSizeMake(color.width,color.height);
    NSUInteger number=++submissions;
    [drawable addPresentedHandler:^(id<MTLDrawable> result){
        double when=result.presentedTime;
        dispatch_async(dispatch_get_main_queue(),^{
            if(when>0 && number>self->shown && CGSizeEqualToSize(size,self->expected)){
                self->shown=number;
                self->ready=YES;
            }
        });
    }];
    return [super render:pass drawable:drawable queued:queued];
}
@end

static void waitFor(BOOL (^check)(void),const char *step){
    NSTimeInterval start=CACurrentMediaTime();
    while(!check()) @autoreleasepool {
        require(CACurrentMediaTime()-start<5.,step);
        NSDate *deadline=[NSDate dateWithTimeIntervalSinceNow:.01];
        NSEvent *event=[NSApp nextEventMatchingMask:NSEventMaskAny untilDate:deadline
                      inMode:NSDefaultRunLoopMode dequeue:YES];
        if(event)[NSApp sendEvent:event];
        [NSApp updateWindows];
    }
}

static void expectFrame(NSWindow *window,Probe *probe,NSSize points){
    probe->ready=NO;
    probe->shown=probe->submissions;
    probe->expected=[window convertRectToBacking:(NSRect){NSZeroPoint,points}].size;
    [window setContentSize:points];
    waitFor(^BOOL{return probe->ready;}, "presentation of requested size");
    require(!probe.failed && probe->input.w==points.width && probe->input.h==points.height,
            "current logical size");
    fprintf(stderr,"Presented %.0f x %.0f points at %.0f x %.0f pixels\n",points.width,
            points.height,probe->expected.width,probe->expected.height);
}

int main(int argc,char **argv){
    @autoreleasepool {
        alarm(30);
        require(argc==2,"shader argument");
        NSApplication *app=[NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        NSScreen *screen=NSScreen.mainScreen;
        require(screen && !CGDisplayIsAsleep([screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue]),
                "awake display required");
        NSString *code=[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:NULL];
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        Probe *r=[Probe new];
        NSUInteger samples=[device supportsTextureSampleCount:4]?4:1;
        require(device && code && [r setup:device shader:code cb:sampleFrame host:NULL samples:samples],
                "renderer setup");
        NSRect bounds=NSMakeRect(NSMinX(screen.visibleFrame)+24,NSMinY(screen.visibleFrame)+32,320,200);
        NSWindow *win=[[NSWindow alloc]initWithContentRect:bounds styleMask:NSWindowStyleMaskTitled|
            NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
        win.releasedWhenClosed=NO;
        win.title=@"Astral Explorers · Display check";
        GameView *view=[[GameView alloc]initWithFrame:bounds device:device];
        view.paused=YES;view.enableSetNeedsDisplay=NO;
        view.sampleCount=samples;view.clearDepth=0.;
        view.depthStencilPixelFormat=MTLPixelFormatDepth32Float;
        view.colorPixelFormat=MTLPixelFormatBGRA8Unorm;
        ((CAMetalLayer*)view.layer).displaySyncEnabled=NO;
        r->_continuousView=view;
        view.controls=&r->input;
        view.delegate=r;win.delegate=r;win.contentView=view;
        [win orderFrontRegardless];
        view.continuous=YES;[view requestFrame];
        expectFrame(win,r,bounds.size);
        expectFrame(win,r,NSMakeSize(453,269));
        [win miniaturize:nil];
        waitFor(^BOOL{return win.miniaturized && !(win.occlusionState & NSWindowOcclusionStateVisible);},
                "minimize");
        NSUInteger paused=r->submissions;
        [view requestFrame];
        double end=CACurrentMediaTime()+.15;
        waitFor(^BOOL{return CACurrentMediaTime()>=end;}, "minimized interval");
        require(paused==r->submissions,"no hidden submissions");
        [win deminiaturize:nil];
        expectFrame(win,r,NSMakeSize(453,269));
        expectFrame(win,r,bounds.size);
        view.continuous=NO;view.delegate=nil;view.controls=NULL;r->_continuousView=nil;
        win.delegate=nil;
        [win close];
    }
    return 0;
}
