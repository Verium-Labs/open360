#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOCFPlugIn.h>
#include <IOKit/usb/IOUSBLib.h>
static int number(io_service_t s, CFStringRef key) {
  CFTypeRef v = IORegistryEntryCreateCFProperty(s, key, NULL, 0);
  int n = -1;
  if (v) {
    if (CFGetTypeID(v) == CFNumberGetTypeID())
      CFNumberGetValue(v, kCFNumberIntType, &n);
    CFRelease(v);
  }
  return n;
}
typedef IOUSBInterfaceInterface **LinkHandle;
LinkHandle camera_open(void) {
  io_iterator_t iter;
  if (IOServiceGetMatchingServices(0, IOServiceMatching("IOUSBHostInterface"),
                                   &iter))
    return NULL;
  io_service_t s;
  LinkHandle h = NULL;
  while (!h && (s = IOIteratorNext(iter))) {
    if (number(s, CFSTR("idVendor")) == 0x2e1a &&
        number(s, CFSTR("idProduct")) == 0x4c01 &&
        number(s, CFSTR("bInterfaceNumber")) == 0) {
      IOCFPlugInInterface **p = NULL;
      SInt32 score;
      if (!IOCreatePlugInInterfaceForService(s, kIOUSBInterfaceUserClientTypeID,
                                             kIOCFPlugInInterfaceID, &p,
                                             &score) &&
          p) {
        (*p)->QueryInterface(p, CFUUIDGetUUIDBytes(kIOUSBInterfaceInterfaceID),
                             (LPVOID *)&h);
        (*p)->Release(p);
      }
    }
    IOObjectRelease(s);
  }
  IOObjectRelease(iter);
  return h;
}
int transfer(LinkHandle h, int write, int unit, int sel, void *buf, int len) {
  IOUSBDevRequest req = {
      write ? 0x21 : 0xa1, write ? 1 : 0x81, sel << 8, unit << 8, len, buf, 0};
  int rc = (*h)->ControlRequest(h, 0, &req);
  return rc ? rc : (!write && req.wLenDone != (UInt32)len);
}
void camera_close(LinkHandle h) { (*h)->Release(h); }
#import <AVFoundation/AVFoundation.h>
#import <AppKit/AppKit.h>
static AVCaptureSession *session;
static AVCaptureVideoPreviewLayer *layer;
static NSView *host;
static dispatch_queue_t sessionQueue;
void preview_stop(LinkHandle camera) {
  [layer removeFromSuperlayer];
  layer = nil;
  [host removeFromSuperview];
  host = nil;
  AVCaptureSession *old = session;
  session = nil;
  if (old)
    dispatch_async(sessionQueue, ^{
      [old stopRunning];
    });
}
int preview_start(LinkHandle camera, void *view) {
  AVAuthorizationStatus auth =
      [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
  if (auth == AVAuthorizationStatusNotDetermined) {
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo
                             completionHandler:^(BOOL granted){
                             }];
    return 2;
  }
  if (auth != AVAuthorizationStatusAuthorized)
    return 3;
  AVCaptureDevice *link = nil;
  AVCaptureDeviceDiscoverySession *devices = [AVCaptureDeviceDiscoverySession
      discoverySessionWithDeviceTypes:@[ AVCaptureDeviceTypeExternalUnknown ]
                            mediaType:AVMediaTypeVideo
                             position:AVCaptureDevicePositionUnspecified];
  for (AVCaptureDevice *d in devices.devices) {
    if ([d.localizedName isEqualToString:@"Insta360 Link"] &&
        [d.uniqueID.lowercaseString hasSuffix:@"2e1a4c01"]) {
      link = d;
      break;
    }
  }
  if (!link)
    return 1;
  AVCaptureDeviceInput *input =
      [AVCaptureDeviceInput deviceInputWithDevice:link error:NULL];
  if (!input)
    return 1;
  AVCaptureSession *next = [AVCaptureSession new];
  if (![next canAddInput:input])
    return 1;
  [next addInput:input];
  if ([next canSetSessionPreset:AVCaptureSessionPreset1280x720])
    next.sessionPreset = AVCaptureSessionPreset1280x720;
  layer = [AVCaptureVideoPreviewLayer layerWithSession:next];
  layer.videoGravity = AVLayerVideoGravityResizeAspect;
  host = [NSView new];
  host.wantsLayer = YES;
  host.layer.cornerRadius = 9;
  host.layer.masksToBounds = YES;
  [host.layer addSublayer:layer];
  [(__bridge NSView *)view addSubview:host];
  session = next;
  if (!sessionQueue)
    sessionQueue = dispatch_queue_create("open360.video", DISPATCH_QUEUE_SERIAL);
  dispatch_async(sessionQueue, ^{
    [next startRunning];
  });
  return 0;
}
void preview_rect(LinkHandle camera, int x, int y, int w, int h) {
  if (!host)
    return;
  [CATransaction begin];
  [CATransaction setDisableActions:YES];
  NSView *parent = host.superview;
  host.frame = NSMakeRect(
      x, parent.isFlipped ? y : parent.bounds.size.height - y - h, w, h);
  layer.frame = host.bounds;
  [CATransaction commit];
}

// Request one video sample only while the user is assigning a preview thumbnail.
#import <CoreImage/CoreImage.h>
@interface Open360Sample : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>
@property(nonatomic,strong) dispatch_semaphore_t ready;
@property(atomic,strong) NSData *png;
@end
@implementation Open360Sample
-(void)captureOutput:(AVCaptureOutput *)output didOutputSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection {
 @autoreleasepool {
 if(self.png)return;
 CVPixelBufferRef buffer=CMSampleBufferGetImageBuffer(sample);
 if(!buffer)return;
 CIImage *frame=[CIImage imageWithCVPixelBuffer:buffer];
 CGRect b=frame.extent;
 CGFloat side=MIN(b.size.width,b.size.height);
 if(side<1)return;
 CGRect square=CGRectMake(CGRectGetMidX(b)-side/2,CGRectGetMidY(b)-side/2,side,side);
 CIImage *thumb=[[frame imageByCroppingToRect:square] imageByApplyingTransform:CGAffineTransformMakeScale(160/side,160/side)];
 CGColorSpaceRef space=CGColorSpaceCreateDeviceRGB();
 self.png=[[CIContext contextWithOptions:nil] PNGRepresentationOfImage:thumb format:kCIFormatRGBA8 colorSpace:space options:@{}];
 CGColorSpaceRelease(space);
 dispatch_semaphore_signal(self.ready);
 }
}
@end
int thumbnail(LinkHandle camera,unsigned char *dest,int capacity) {
 AVCaptureSession *live=session;
 if(!live||!live.isRunning)return 0;
 AVCaptureVideoDataOutput *output=[AVCaptureVideoDataOutput new];
 if(![live canAddOutput:output])return 0;
 Open360Sample *receiver=[Open360Sample new];
 receiver.ready=dispatch_semaphore_create(0);
 [output setSampleBufferDelegate:receiver queue:dispatch_queue_create("open360.thumbnail",DISPATCH_QUEUE_SERIAL)];
 [live addOutput:output];
 dispatch_semaphore_wait(receiver.ready,dispatch_time(DISPATCH_TIME_NOW,900*NSEC_PER_MSEC));
 [output setSampleBufferDelegate:nil queue:NULL];
 [live removeOutput:output];
 NSData *png=receiver.png;
 if(!png||png.length>capacity)return 0;
 memcpy(dest,png.bytes,png.length);return (int)png.length;
}

#import <malloc/malloc.h>

@interface Open360Menu : NSObject
@property(nonatomic, strong) NSStatusItem *item;
@property(nonatomic, assign) void (*action)(bool);
@end

@implementation Open360Menu
- (void)selectItem:(NSMenuItem *)sender {
    BOOL quit = sender.tag == 1;
    dispatch_async(dispatch_get_main_queue(), ^{ self.action(quit); });
}
- (void)windowClosed:(NSNotification *)note {
    if (![[note.object title] isEqualToString:@"Open 360"]) return;
    // Let GPUI drop the window, image tiles and camera before trimming idle pages.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 500*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        if (!NSApp.keyWindow) malloc_zone_pressure_relief(NULL, 0);
    });
}
@end

void install_menu(void (*action)(bool)) {
    static Open360Menu *controller;
    controller = [Open360Menu new];
    controller.action = action;
    controller.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
    NSStatusBarButton *button = controller.item.button;
    button.toolTip = @"Open 360";
    button.image = [NSImage imageWithSystemSymbolName:@"web.camera" accessibilityDescription:@"Open 360"];
    if (!button.image) button.title = @"360";
    NSMenu *menu = [NSMenu new];
    NSMenuItem *show = [menu addItemWithTitle:@"Show Open 360" action:@selector(selectItem:) keyEquivalent:@""];
    show.target = controller;
    [menu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *quit = [menu addItemWithTitle:@"Quit Open 360" action:@selector(selectItem:) keyEquivalent:@"q"];
    quit.tag = 1;
    quit.target = controller;
    controller.item.menu = menu;
    NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
    [nc addObserver:controller selector:@selector(windowClosed:) name:NSWindowWillCloseNotification object:nil];
}
