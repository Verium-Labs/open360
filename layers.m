#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

typedef struct {float x,y,w,h;} Rect360;
typedef struct {
    Rect360 rect, clip;
    float radius,border,shadow,opacity;
    uint32_t fill,stroke,kind,tile;
} Item360;

// GPUI's AppKit view owns this backing layer. Its camera subview stays above
// the scene. The scene itself has no window-sized bitmap or Metal drawable.
@interface Open360Root : CALayer
@property(nonatomic,strong) CALayer *scene;
@property(nonatomic,strong) NSMutableArray<CALayer *> *nodes;
@property(nonatomic) NSUInteger used;
@end
@implementation Open360Root
@end
@interface Open360Sprite : CALayer
@property(nonatomic) uint32_t tile;
@property(nonatomic) uint32_t tint;
@end
@implementation Open360Sprite
@end

void *o360_layer(void) {
    Open360Root *root = [Open360Root layer];
    root.needsDisplayOnBoundsChange = YES;
    root.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable;
    root.nodes = [NSMutableArray array];
    root.scene = [CALayer layer];
    [root addSublayer:root.scene];
    return (__bridge_retained void *)root;
}
void o360_release(void *p) { CFRelease(p); }
void o360_begin(Open360Root *root) {
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    root.used = 0;
    root.scene.frame = root.bounds;
    root.scene.geometryFlipped = !root.geometryFlipped;
}

static CGColorRef nativeColor(uint32_t c) {
    return [NSColor colorWithSRGBRed:(c>>24)/255. green:((c>>16)&255)/255.
                                blue:((c>>8)&255)/255. alpha:(c&255)/255.].CGColor;
}

static id spriteImage(const Item360 *i, const uint8_t *bytes, size_t w, size_t h) {
    NSMutableData *data = [NSMutableData dataWithLength:w*h*4];
    if (i->kind==2) memcpy(data.mutableBytes,bytes,data.length);
    else {
        uint8_t *dst = data.mutableBytes;
        for (size_t j=0;j<w*h;j++) {
            unsigned a = (bytes[j]*(i->fill&255)+127)/255;
            for(int k=0;k<3;k++) *dst++ = ((((i->fill>>(8+8*k))&255)*a)+127)/255;
            *dst++=a;
        }
    }
    CGDataProviderRef provider=CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image=CGImageCreate(w,h,8,32,w*4,space,kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst,provider,NULL,true,kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return CFBridgingRelease(image);
}

void o360_item(Open360Root *root, const Item360 *i, const uint8_t *bytes, size_t w, size_t h) {
    CGFloat scale=root.contentsScale;
    Rect360 r=i->rect, c=i->clip;
    CGRect box=CGRectMake(r.x/scale,r.y/scale,r.w/scale,r.h/scale);
    CGRect visible=CGRectIntersection(box,CGRectMake(c.x/scale,c.y/scale,c.w/scale,c.h/scale));
    if(CGRectIsEmpty(visible))return;
    Class cls=bytes ? Open360Sprite.class : (i->kind==3 ? CAGradientLayer.class : CALayer.class);
    NSUInteger index=root.used++;
    CALayer *clip;
    if(index==root.nodes.count) {
        clip=[CALayer layer];
        [root.nodes addObject:clip];
        [root.scene addSublayer:clip];
    } else clip=root.nodes[index];
    CALayer *node=clip.sublayers.firstObject;
    if(![node isMemberOfClass:cls]){
        [node removeFromSuperlayer];
        node=[cls layer];
        [clip addSublayer:node];
    }
    clip.frame=visible;
    clip.masksToBounds=!CGRectEqualToRect(visible,box);
    node.frame=CGRectOffset(box,-visible.origin.x,-visible.origin.y);
    node.opacity=i->opacity;
    node.cornerRadius=MIN(i->radius/scale, MIN(box.size.width,box.size.height)*0.5);
    if(bytes) {
        Open360Sprite *s=(Open360Sprite *)node;
        if(!s.contents||s.tile!=i->tile||s.tint!=i->fill){
            s.contents=spriteImage(i,bytes,w,h);
            s.tile=i->tile;
            s.tint=i->fill;
        }
        s.masksToBounds=node.cornerRadius>0;
    } else if(i->kind==3) {
        CAGradientLayer *g=(CAGradientLayer *)node;
        g.colors=@[(__bridge id)nativeColor(0x142d30ff),(__bridge id)nativeColor(0x0b1016ff)];
        g.startPoint=CGPointMake(0.25,0);
        g.endPoint=CGPointMake(0.75,1);
        g.masksToBounds=YES;
    } else {
        node.backgroundColor=nativeColor(i->fill);
        node.borderWidth=i->border/scale;
        node.borderColor=nativeColor(i->stroke);
        node.shadowOpacity=i->shadow>0 ? 1 : 0;
        if(i->shadow>0){
            node.shadowRadius=i->shadow/(2*scale);
            node.shadowOffset=CGSizeZero;
        }
    }
}
void o360_end(Open360Root *root) {
    while(root.nodes.count>root.used) {
        [root.nodes.lastObject removeFromSuperlayer];
        [root.nodes removeLastObject];
    }
    [CATransaction commit];
}
