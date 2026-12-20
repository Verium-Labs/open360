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
// The USB location is also the high word of AVFoundation's USB uniqueID.
// Match control and video to the same port when several Links are attached.
static LinkHandle find_link(uint32_t wanted, uint32_t *actual,
                            uint32_t *ids, int capacity) {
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
      io_registry_entry_t parent;
      int port = number(s, CFSTR("locationID"));
      if (port == -1 && IORegistryEntryGetParentEntry(s, kIOServicePlane, &parent) == KERN_SUCCESS) {
        port = number(parent, CFSTR("locationID"));
        IOObjectRelease(parent);
      }
      uint32_t id = port == -1 ? 0 : (uint32_t)port;
      if (ids || (wanted && wanted != id)) {
        if (ids && capacity > 0 && id) {
          *ids++ = id;
          capacity--;
        }
        IOObjectRelease(s);
        continue;
      }
      *actual = id;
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
LinkHandle camera_open(uint32_t wanted, uint32_t *actual) {
  return find_link(wanted, actual, NULL, 0);
}
void camera_ids(uint32_t *ids, int capacity) {
  find_link(0, NULL, ids, capacity);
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
@class Open360Sample;
@interface Open360Preview : NSObject
@property(nonatomic, strong) AVCaptureSession *session;
@property(nonatomic, strong) NSView *host;
@property(nonatomic, strong) AVCaptureDevice *device;
@property(nonatomic, strong) dispatch_semaphore_t started;
@property(nonatomic) BOOL ready;
@property(nonatomic, strong) Open360Sample *capture;
@property(nonatomic, strong) AVCaptureSession *microphone;
@property(nonatomic, strong) AVCaptureVideoDataOutput *output;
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

int preview_start(void *view, void **token, uint32_t port, uint32_t height, uint32_t fps) {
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
        [d.uniqueID.lowercaseString hasSuffix:@"2e1a4c01"] &&
        (!port || (strtoull(d.uniqueID.UTF8String, NULL, 16) >> 32) == port)) {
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
  AVCaptureDeviceFormat *chosen = nil;
  CMTime duration = CMTimeMake(1, fps);
  for (AVCaptureDeviceFormat *format in link.formats) {
    CMVideoDimensions size = CMVideoFormatDescriptionGetDimensions(format.formatDescription);
    if (size.height != (int)height || size.width != (int)height * 16 / 9) continue;
    for (AVFrameRateRange *range in format.videoSupportedFrameRateRanges) {
      // USB cameras may report nominal 30 fps as 29.97.
      if (range.minFrameRate > fps + 0.05 || range.maxFrameRate < fps - 0.05) continue;
      chosen = format;
      duration = CMTimeMaximum(range.minFrameDuration, CMTimeMinimum(duration, range.maxFrameDuration));
      break;
    }
    if (chosen) break;
  }
  if (!chosen) return 4;
  if (![link lockForConfiguration:NULL]) return 1;
  [next beginConfiguration];
  link.activeFormat = chosen;
  link.activeVideoMinFrameDuration = duration;
  link.activeVideoMaxFrameDuration = duration;
  [link unlockForConfiguration];
  [next commitConfiguration];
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

// One video data output per preview, shared between stills and the encoder.
// The delegate queue owns all access to the writer and sample timestamps.
#import <CoreImage/CoreImage.h>
static const int audioRate = 48000;
@interface Open360Sample : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate,
                                      AVCaptureAudioDataOutputSampleBufferDelegate>
@property(nonatomic,strong) dispatch_queue_t queue;
@property(nonatomic,strong) dispatch_semaphore_t ready;
@property(nonatomic,strong) NSData *png;
@property(nonatomic) BOOL thumbnail;
@property(nonatomic,strong) AVAssetWriter *writer;
@property(nonatomic,strong) AVAssetWriterInput *input;
@property(nonatomic,strong) AVAssetWriterInput *audio;
@property(nonatomic,strong) AVCaptureAudioDataOutput *source;
@property(nonatomic,strong) NSMutableData *pcm;
@property(nonatomic) int64_t audioFrames;
@property(nonatomic) CMTime origin, nextFrame;
@property(nonatomic) BOOL paused, resume;
@property(nonatomic) BOOL wroteFrame;
@property(nonatomic) BOOL failed;
@end
@implementation Open360Sample
// Keep AAC on the video timeline, padding muted intervals with silence.
// The bounded queue decouples camera timing from microphone device changes.
- (BOOL)writeAudioTo:(CMTime)end {
  int64_t target = CMTimeConvertScale(end, audioRate, kCMTimeRoundingMethod_Default).value;
  while (self.audioFrames < target && self.audio.readyForMoreMediaData) {
    CMItemCount count = MIN(4096, target - self.audioFrames);
    size_t bytes = count * sizeof(int16_t);
    CMBlockBufferRef block = NULL;
    if (CMBlockBufferCreateWithMemoryBlock(NULL, NULL, bytes, NULL, NULL, 0,
          bytes, kCMBlockBufferAssureMemoryNowFlag, &block)) return NO;
    size_t used = MIN(bytes, self.pcm.length);
    OSStatus status = 0;
    if (used) {
      status = CMBlockBufferReplaceDataBytes(self.pcm.bytes, block, 0, used);
      [self.pcm replaceBytesInRange:NSMakeRange(0, used) withBytes:NULL length:0];
    }
    if (!status && used < bytes)
      status = CMBlockBufferFillDataBytes(0, block, used, bytes-used);
    CMSampleBufferRef data = NULL;
    if (!status)
      status = CMAudioSampleBufferCreateReadyWithPacketDescriptions(NULL, block,
          self.audio.sourceFormatHint, count, CMTimeMake(self.audioFrames, audioRate), NULL, &data);
    CFRelease(block);
    if (status) return NO;
    BOOL ok = [self.audio appendSampleBuffer:data];
    CFRelease(data);
    if (!ok) return NO;
    self.audioFrames += count;
  }
  return YES;
}

- (void)writeVideo:(CMSampleBufferRef)sample {
  CMSampleTimingInfo timing;
  if (CMSampleBufferGetSampleTimingInfo(sample, 0, &timing)) return;
  if (!CMTIME_IS_NUMERIC(timing.duration) || timing.duration.value <= 0)
    timing.duration = CMTimeMake(1, 30);
  if (!self.wroteFrame || self.resume) {
    if (!self.wroteFrame) {
      self.nextFrame = kCMTimeZero;
      [self.writer startSessionAtSourceTime:kCMTimeZero];
    }
    self.origin = CMTimeSubtract(timing.presentationTimeStamp, self.nextFrame);
    self.resume = NO;
  }
  timing.presentationTimeStamp = CMTimeSubtract(timing.presentationTimeStamp, self.origin);
  timing.decodeTimeStamp = kCMTimeInvalid;
  CMSampleBufferRef frame = NULL;
  if (CMSampleBufferCreateCopyWithNewTiming(NULL, sample, 1, &timing, &frame)) {
    self.failed = YES;
    return;
  }
  if ([self.input appendSampleBuffer:frame]) {
    self.wroteFrame = YES;
    self.nextFrame = CMTimeAdd(timing.presentationTimeStamp, timing.duration);
    self.failed = ![self writeAudioTo:self.nextFrame];
  } else {
    self.failed = YES;
  }
  CFRelease(frame);
}
- (void)captureOutput:(AVCaptureOutput *)output
    didOutputSampleBuffer:(CMSampleBufferRef)sample
           fromConnection:(AVCaptureConnection *)connection {
  @autoreleasepool {
    if ([output isKindOfClass:AVCaptureAudioDataOutput.class]) {
      if (output != self.source || self.paused || self.failed) return;
      CMBlockBufferRef block = CMSampleBufferGetDataBuffer(sample);
      if (!block) return;
      size_t bytes = CMBlockBufferGetDataLength(block);
      size_t old = self.pcm.length;
      if (old + bytes > audioRate / 2) return; // at most 250ms of mono PCM16
      self.pcm.length = old + bytes;
      if (CMBlockBufferCopyDataBytes(block, 0, bytes, (char *)self.pcm.mutableBytes + old))
        self.pcm.length = old;
      return;
    }
    if (self.writer && !self.failed && !self.paused && self.input.readyForMoreMediaData)
      [self writeVideo:sample];
    if (!self.ready || self.png) return;
    CVPixelBufferRef buffer = CMSampleBufferGetImageBuffer(sample);
    if (!buffer) return;
    CIImage *frame = [CIImage imageWithCVPixelBuffer:buffer];
    if (self.thumbnail) {
      CGRect b = frame.extent;
      CGFloat side = MIN(b.size.width, b.size.height);
      if (side < 1) return;
      CGRect square = CGRectMake(CGRectGetMidX(b)-side/2, CGRectGetMidY(b)-side/2, side, side);
      frame = [[frame imageByCroppingToRect:square]
          imageByApplyingTransform:CGAffineTransformMakeScale(160/side,160/side)];
    }
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    self.png = [[CIContext contextWithOptions:nil] PNGRepresentationOfImage:frame
        format:kCIFormatRGBA8 colorSpace:space options:@{}];
    CGColorSpaceRelease(space);
    dispatch_semaphore_signal(self.ready);
  }
}
@end

static Open360Sample *attachCapture(Open360Preview *preview) {
  if (preview.capture) return preview.capture;
  AVCaptureVideoDataOutput *output = [AVCaptureVideoDataOutput new];
  if (!preview.session.isRunning || ![preview.session canAddOutput:output]) return nil;
  Open360Sample *receiver = [Open360Sample new];
  receiver.queue = dispatch_queue_create("open360.frames", DISPATCH_QUEUE_SERIAL);
  output.alwaysDiscardsLateVideoFrames = YES;
  [output setSampleBufferDelegate:receiver queue:receiver.queue];
  [preview.session addOutput:output];
  preview.capture = receiver;
  preview.output = output;
  return receiver;
}

static void detachCapture(Open360Preview *preview) {
  [preview.output setSampleBufferDelegate:nil queue:NULL];
  [preview.session removeOutput:preview.output];
  preview.output = nil;
  preview.capture = nil;
}

int thumbnail(void *token, unsigned char *dest, int capacity, int full) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    BOOL temporary = !preview.capture;
    Open360Sample *receiver = attachCapture(preview);
    if (!receiver) return 0;
    dispatch_semaphore_t ready = dispatch_semaphore_create(0);
    dispatch_sync(receiver.queue, ^{
      receiver.ready = ready;
      receiver.thumbnail = !full;
    });
    dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 1500 * NSEC_PER_MSEC));
    __block NSData *png;
    dispatch_sync(receiver.queue, ^{
      png = receiver.png;
      receiver.png = nil;
      receiver.ready = nil;
    });
    if (temporary) detachCapture(preview);
    if (!png || capacity <= 0 || png.length > (NSUInteger)capacity) return 0;
    memcpy(dest, png.bytes, png.length);
    return (int)png.length;
  }
}

static AVAssetWriterInput *audioTrack(void) {
  AudioStreamBasicDescription pcm = {
    .mSampleRate = audioRate, .mFormatID = kAudioFormatLinearPCM,
    .mFormatFlags = kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
    .mBytesPerPacket = 2, .mFramesPerPacket = 1, .mBytesPerFrame = 2,
    .mChannelsPerFrame = 1, .mBitsPerChannel = 16
  };
  CMAudioFormatDescriptionRef format = NULL;
  if (CMAudioFormatDescriptionCreate(NULL, &pcm, 0, NULL, 0, NULL, NULL, &format)) return nil;
  NSDictionary *aac = @{ AVFormatIDKey:@(kAudioFormatMPEG4AAC),
    AVSampleRateKey:@(audioRate), AVNumberOfChannelsKey:@1, AVEncoderBitRateKey:@96000 };
  AVAssetWriterInput *track = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio
      outputSettings:aac sourceFormatHint:format];
  CFRelease(format);
  track.expectsMediaDataInRealTime = YES;
  return track;
}

int recording_start(void *token, const char *path) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    if (preview.capture) return 0;
    NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
    AVFileType type = [url.pathExtension isEqualToString:@"mov"] ? AVFileTypeQuickTimeMovie : AVFileTypeMPEG4;
    AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url fileType:type error:nil];
    if (!writer) return 0;
    Open360Sample *receiver = attachCapture(preview);
    if (!receiver) return 0;
    int width = 0, height = 0;
    preview_size(token, &width, &height);
    NSDictionary *settings = @{ AVVideoCodecKey:AVVideoCodecTypeH264,
                                 AVVideoWidthKey:@(width), AVVideoHeightKey:@(height) };
    AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo
                                                                 outputSettings:settings];
    input.expectsMediaDataInRealTime = YES;
    AVAssetWriterInput *audio = audioTrack();
    if (audio && [writer canAddInput:input] && [writer canAddInput:audio]) {
      [writer addInput:input];
      [writer addInput:audio];
      if ([writer startWriting]) {
        dispatch_sync(receiver.queue, ^{
          receiver.input = input;
          receiver.audio = audio;
          receiver.pcm = [NSMutableData data];
          receiver.writer = writer;
        });
        return 1;
      }
    }
    detachCapture(preview);
    return 0;
  }
}

void microphones(void *context, void (*emit)(void *, const char *, const char *)) {
  @autoreleasepool {
    NSArray *types;
    if (@available(macOS 14.0, *)) {
      types = @[AVCaptureDeviceTypeMicrophone, AVCaptureDeviceTypeExternal];
    } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
      types = @[AVCaptureDeviceTypeBuiltInMicrophone, AVCaptureDeviceTypeExternalUnknown];
#pragma clang diagnostic pop
    }
    AVCaptureDeviceDiscoverySession *devices = [AVCaptureDeviceDiscoverySession
        discoverySessionWithDeviceTypes:types mediaType:AVMediaTypeAudio
        position:AVCaptureDevicePositionUnspecified];
    for (AVCaptureDevice *device in devices.devices)
      emit(context, device.uniqueID.UTF8String, device.localizedName.UTF8String);
  }
}

void recording_pause(void *token, int paused) {
  Open360Preview *preview = (__bridge Open360Preview *)token;
  Open360Sample *receiver = preview.capture;
  if (!receiver) return;
  dispatch_sync(receiver.queue, ^{
    if (receiver.paused && !paused) receiver.resume = YES;
    receiver.paused = paused != 0;
    receiver.pcm.length = 0;
  });
  if (paused) [preview.microphone stopRunning];
  else [preview.microphone startRunning];
}

// Independent mic sessions let the user change devices without interrupting video.
int recording_mic(void *token, const char *identifier) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    Open360Sample *receiver = preview.capture;
    if (!receiver) return 0;
    if (!identifier) {
      dispatch_sync(receiver.queue, ^{
        receiver.source = nil;
        receiver.pcm.length = 0;
      });
      [preview.microphone stopRunning];
      preview.microphone = nil;
      return 1;
    }
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusNotDetermined) {
      [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio
          completionHandler:^(BOOL granted){ (void)granted; }];
      return 2;
    }
    if (status != AVAuthorizationStatusAuthorized) return 0;
    AVCaptureDevice *device = *identifier
        ? [AVCaptureDevice deviceWithUniqueID:[NSString stringWithUTF8String:identifier]]
        : [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeAudio];
    if (![device hasMediaType:AVMediaTypeAudio]) return 0;
    AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:device error:NULL];
    AVCaptureSession *session = [AVCaptureSession new];
    if (!input || ![session canAddInput:input]) return 0;
    [session addInput:input];
    AVCaptureAudioDataOutput *output = [AVCaptureAudioDataOutput new];
    if (![session canAddOutput:output]) return 0;
    output.audioSettings = @{ AVFormatIDKey:@(kAudioFormatLinearPCM),
      AVSampleRateKey:@(audioRate), AVNumberOfChannelsKey:@1,
      AVLinearPCMBitDepthKey:@16, AVLinearPCMIsFloatKey:@NO,
      AVLinearPCMIsBigEndianKey:@NO, AVLinearPCMIsNonInterleaved:@NO };
    [output setSampleBufferDelegate:receiver queue:receiver.queue];
    [session addOutput:output];
    __block BOOL paused;
    dispatch_sync(receiver.queue, ^{ paused = receiver.paused; });
    if (!paused) {
      [session startRunning];
      if (!session.isRunning) return 0;
    }
    dispatch_sync(receiver.queue, ^{
      receiver.source = output;
      receiver.pcm.length = 0;
    });
    [preview.microphone stopRunning];
    preview.microphone = session;
    return 1;
  }
}

int recording_stop(void *token) {
  @autoreleasepool {
    Open360Preview *preview = (__bridge Open360Preview *)token;
    Open360Sample *receiver = preview.capture;
    if (!receiver) return 0;
    recording_mic(token, NULL);
    detachCapture(preview);
    __block AVAssetWriter *writer;
    dispatch_sync(receiver.queue, ^{
      writer = receiver.writer;
      receiver.writer = nil;
      if (receiver.wroteFrame && writer.status == AVAssetWriterStatusWriting) {
        [receiver.input markAsFinished];
        [receiver.audio markAsFinished];
      }
    });
    if (writer.status != AVAssetWriterStatusWriting) return 0;
    if (!receiver.wroteFrame) {
      [writer cancelWriting];
      return 0;
    }
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    return !receiver.failed && writer.status == AVAssetWriterStatusCompleted;
  }
}
