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

void controller_set_dock_visible(bool visible) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [NSApp setActivationPolicy:visible ? NSApplicationActivationPolicyRegular
                                      : NSApplicationActivationPolicyAccessory];
    if (visible)
      [NSApp activateIgnoringOtherApps:YES];
  });
}

// Owned by one PreviewTarget. The engine can drop a pending preview before it
// receives the result of the main-thread mount, including during window close.
@interface Open360Preview : NSObject
@property(nonatomic, strong) AVCaptureSession *session;
@property(nonatomic, strong) NSView *host;
@property(nonatomic, strong) AVCaptureDevice *device;
@property(nonatomic, strong) dispatch_semaphore_t started;
@property(nonatomic) BOOL ready;
@end
@implementation Open360Preview
@end

static dispatch_queue_t sessionQueue;

void preview_stop(void *token) {
  // Always release the retained view on AppKit's thread. Avoid synchronously
  // waiting on that thread while NSH is tearing down its engine.
  dispatch_async(dispatch_get_main_queue(), ^{
    Open360Preview *preview = CFBridgingRelease(token);
    AVCaptureVideoPreviewLayer *layer = (AVCaptureVideoPreviewLayer *)preview.host.layer;
    [preview.host removeFromSuperview];
    layer.session = nil;
    preview.host.layer = nil;
    AVCaptureSession *old = preview.session;
    dispatch_async(sessionQueue, ^{
      @autoreleasepool {
        [old stopRunning];
        for (AVCaptureInput *input in old.inputs)
          [old removeInput:input];
      }
    });
  });
}

int preview_start(void *view, void **token) {
  NSView *parent = (__bridge NSView *)view;
  if (!parent.window.isVisible)
    return 1;
  AVAuthorizationStatus auth =
      [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
  if (auth == AVAuthorizationStatusNotDetermined) {
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo
                             completionHandler:^(BOOL granted) { (void)granted; }];
    return 2;
  }
  if (auth != AVAuthorizationStatusAuthorized)
    return 3;
  AVCaptureDevice *link = nil;
  AVCaptureDeviceType external;
  if (@available(macOS 14.0, *)) {
    external = AVCaptureDeviceTypeExternal;
  } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    external = AVCaptureDeviceTypeExternalUnknown;
#pragma clang diagnostic pop
  }
  AVCaptureDeviceDiscoverySession *devices = [AVCaptureDeviceDiscoverySession
      discoverySessionWithDeviceTypes:@[ external ]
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
  AVCaptureVideoPreviewLayer *layer = [AVCaptureVideoPreviewLayer layerWithSession:next];
  if (layer.connection.isVideoMirroringSupported) {
    layer.connection.automaticallyAdjustsVideoMirroring = NO;
    layer.connection.videoMirrored = NO;
  }
  layer.videoGravity = AVLayerVideoGravityResizeAspect;
  layer.cornerRadius = 9;
  layer.masksToBounds = YES;
  // A layer-hosting subview follows its NSH element directly, including
  // titlebar insets, resizing and backing scale changes.
  NSView *host = [[NSView alloc] initWithFrame:parent.bounds];
  host.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
  host.layer = layer;
  host.wantsLayer = YES;
  [parent addSubview:host];
  Open360Preview *preview = [Open360Preview new];
  preview.started = dispatch_semaphore_create(0);
  preview.session = next;
  preview.device = link;
  preview.host = host;
  *token = (__bridge_retained void *)preview;
  if (!sessionQueue)
    sessionQueue = dispatch_queue_create("open360.video", DISPATCH_QUEUE_SERIAL);
  dispatch_async(sessionQueue, ^{
    [next startRunning];
    dispatch_async(dispatch_get_main_queue(), ^{
      preview.ready = next.isRunning && layer.connection.isActive &&
          host.window && !host.hiddenOrHasHiddenAncestor && !NSIsEmptyRect(host.visibleRect) &&
          layer.superlayer && !CGRectIsEmpty(layer.bounds);
      if (getenv("OPEN360_PREVIEW_DEBUG"))
        NSLog(@"Open360 Link preview running=%d active=%d attached=%d visible=%@ layer=%@",
              next.isRunning, layer.connection.isActive, layer.superlayer != nil,
              NSStringFromRect(host.visibleRect), NSStringFromRect(layer.bounds));
      dispatch_semaphore_signal(preview.started);
    });
  });
  return 0;
}
// Only the background worker waits. AppKit remains free to attach the layer.
int preview_wait(void *token) {
  Open360Preview *preview = (__bridge Open360Preview *)token;
  return dispatch_semaphore_wait(preview.started, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) == 0 && preview.ready;
}
void preview_size(void *token, int *width, int *height) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    AVCaptureDeviceFormat *format = preview.device.activeFormat;
    if (!format) return;
    CMVideoDimensions size = CMVideoFormatDescriptionGetDimensions(format.formatDescription);
    *width = size.width;
    *height = size.height;
  }
}

int preview_mirror(void *token, int enabled) {
  Open360Preview *preview = (__bridge Open360Preview *)token;
  dispatch_async(dispatch_get_main_queue(), ^{
    // Mirror only the presentation, leaving camera output and captures untouched.
    AVCaptureVideoPreviewLayer *layer = (AVCaptureVideoPreviewLayer *)preview.host.layer;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    if (layer.connection.isVideoMirroringSupported) {
      layer.connection.automaticallyAdjustsVideoMirroring = NO;
      layer.connection.videoMirrored = enabled != 0;
    } else {
      layer.affineTransform = CGAffineTransformMakeScale(enabled ? -1 : 1, 1);
    }
    [CATransaction commit];
  });
  return 1;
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
int thumbnail(void *token, unsigned char *dest, int capacity) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    AVCaptureSession *live = preview.session;
    if (!live.isRunning)
      return 0;
    AVCaptureVideoDataOutput *output = [AVCaptureVideoDataOutput new];
    if (![live canAddOutput:output])
      return 0;
    Open360Sample *receiver = [Open360Sample new];
    receiver.ready = dispatch_semaphore_create(0);
    [output setSampleBufferDelegate:receiver
                             queue:dispatch_queue_create("open360.thumbnail", DISPATCH_QUEUE_SERIAL)];
    [live addOutput:output];
    dispatch_semaphore_wait(receiver.ready, dispatch_time(DISPATCH_TIME_NOW, 900 * NSEC_PER_MSEC));
    [output setSampleBufferDelegate:nil queue:NULL];
    [live removeOutput:output];
    NSData *png = receiver.png;
    if (!png || capacity <= 0 || png.length > (NSUInteger)capacity)
      return 0;
    memcpy(dest, png.bytes, png.length);
    return (int)png.length;
  }
}
