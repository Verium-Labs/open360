#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

extern void shot(size_t index, int values[4]);
extern void frame_rgba(const int values[4], unsigned char *bytes, size_t capacity);

static NSColor *rgb(int c) {
    return [NSColor colorWithSRGBRed:(c >> 16) / 255. green:((c >> 8) & 255) / 255.
                                blue:(c & 255) / 255. alpha:1];
}

static void style(NSButton *button, BOOL selected) {
    button.layer.backgroundColor = rgb(selected ? 0x63e1bc : 0x24313f).CGColor;
    button.contentTintColor = rgb(selected ? 0x0d141b : 0xffffff);
}

@interface Panel : NSView {
    NSTextField *title, *backend, *heading, *status, *scenes, *placeholder;
    NSTextField *names[4], *readouts[4];
    NSSlider *sliders[4];
    NSButton *toggle, *reset, *presets[3];
    NSView *sidebar;
    NSImageView *image;
    int values[4];
    BOOL on;
}
@end

@implementation Panel
- (BOOL)isFlipped { return YES; }

- (NSTextField *)label:(NSString *)text size:(CGFloat)size color:(int)color {
    NSTextField *label = [NSTextField labelWithString:text];
    label.textColor = rgb(color);
    label.font = [NSFont systemFontOfSize:size];
    [self addSubview:label];
    return label;
}

- (NSButton *)button:(NSString *)name action:(SEL)action {
    NSButton *button = [NSButton buttonWithTitle:name target:self action:action];
    button.font = [NSFont systemFontOfSize:14];
    button.bordered = NO;
    button.wantsLayer = YES;
    button.layer.cornerRadius = 8;
    style(button, NO);
    [self addSubview:button];
    return button;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if (!(self = [super initWithFrame:frame])) return nil;
    self.wantsLayer = YES;
    self.layer.backgroundColor = rgb(0x0d141b).CGColor;
    sidebar = [NSView new];
    sidebar.wantsLayer = YES;
    sidebar.layer.backgroundColor = rgb(0x17222d).CGColor;
    sidebar.layer.cornerRadius = 12;
    [self addSubview:sidebar];
    title = [self label:@"Open 360" size:25 color:0xffffff];
    backend = [self label:@"APPKIT   /   NATIVE" size:12 color:0x63e1bc];
    toggle = [self button:@"" action:@selector(togglePreview:)];
    image = [NSImageView new];
    image.imageScaling = NSImageScaleProportionallyUpOrDown;
    image.wantsLayer = YES;
    image.layer.backgroundColor = rgb(0x080e14).CGColor;
    image.layer.cornerRadius = 10;
    image.layer.masksToBounds = YES;
    [self addSubview:image];
    placeholder = [self label:@"Ready to frame your shot" size:21 color:0xa2b4c3];
    placeholder.alignment = NSTextAlignmentCenter;
    scenes = [self label:@"SCENES" size:12 color:0xa2b4c3];
    status = [self label:@"" size:13 color:0xa2b4c3];
    status.alignment = NSTextAlignmentRight;
    heading = [self label:@"Camera controls" size:20 color:0xffffff];
    for (int i = 0; i < 4; i++) {
        names[i] = [self label:@[@"Zoom",@"Pan",@"Tilt",@"Exposure"][i] size:15 color:0xffffff];
        readouts[i] = [self label:@"" size:14 color:0x63e1bc];
        readouts[i].alignment = NSTextAlignmentRight;
        sliders[i] = [NSSlider sliderWithValue:i ? 0 : 100
                                      minValue:i == 0 ? 100 : i == 3 ? -50 : -100
                                      maxValue:i == 0 ? 300 : i == 3 ? 50 : 100
                                        target:self action:@selector(adjust:)];
        sliders[i].tag = i;
        sliders[i].continuous = YES;
        sliders[i].trackFillColor = rgb(0x63e1bc);
        [self addSubview:sliders[i]];
    }
    for (int i = 0; i < 3; i++) {
        presets[i] = [self button:@[@"01   Wide",@"02   Sunset",@"03   Ridge"][i]
                              action:@selector(recall:)];
        presets[i].tag = i;
    }
    reset = [self button:@"Reset controls" action:@selector(recall:)];
    reset.tag = 0;
    on = ![NSProcessInfo.processInfo.arguments containsObject:@"--paused"];
    [self recall:reset];
    return self;
}

- (void)layout {
    [super layout];
    CGFloat w = self.bounds.size.width, h = self.bounds.size.height;
    CGFloat left = w - 332, x = w - 268;
    title.frame = NSMakeRect(24, 28, 132, 34);
    backend.frame = NSMakeRect(163, 37, 180, 20);
    toggle.frame = NSMakeRect(w - 164, 24, 140, 40);
    sidebar.frame = NSMakeRect(x - 20, 84, 264, h - 108);
    heading.frame = NSMakeRect(x, 104, 224, 26);
    for (int i = 0; i < 4; i++) {
        CGFloat y = 150 + 68 * i;
        names[i].frame = NSMakeRect(x, y, 120, 21);
        readouts[i].frame = NSMakeRect(x + 124, y, 100, 21);
        sliders[i].frame = NSMakeRect(x, y + 24, 224, 24);
    }
    reset.frame = NSMakeRect(x, h - 84, 224, 40);
    image.frame = NSMakeRect(24, 84, left, h - 192);
    placeholder.frame = NSMakeRect(24, NSMidY(image.frame) - 14, left, 28);
    scenes.frame = NSMakeRect(24, h - 95, 100, 20);
    status.frame = NSMakeRect(24 + left - 175, h - 95, 175, 20);
    CGFloat width = (left - 20) / 3;
    for (int i = 0; i < 3; i++)
        presets[i].frame = NSMakeRect(24 + i * (width + 10), h - 64, width, 40);
}

- (void)refresh {
    toggle.title = on ? @"Stop preview" : @"Start preview";
    style(toggle, !on);
    placeholder.hidden = on;
    status.stringValue = on ? @"Simulated preview" : @"Preview off";
    for (int i = 0; i < 4; i++) {
        sliders[i].intValue = values[i];
        readouts[i].stringValue = i ? [NSString stringWithFormat:@"%+d", values[i]]
                                    : [NSString stringWithFormat:@"%.2f×", values[i] / 100.];
    }
    for (int i = 0; i < 3; i++) {
        int candidate[4];
        shot(i, candidate);
        style(presets[i], !memcmp(candidate, values, sizeof values));
    }
    if (!on) { image.image = nil; return; }
    NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc]
        initWithBitmapDataPlanes:NULL pixelsWide:720 pixelsHigh:450 bitsPerSample:8
        samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
        bytesPerRow:720 * 4 bitsPerPixel:32];
    frame_rgba(values, bitmap.bitmapData, bitmap.bytesPerRow * bitmap.pixelsHigh);
    NSImage *frame = [[NSImage alloc] initWithSize:NSMakeSize(720, 450)];
    [frame addRepresentation:bitmap];
    image.image = frame;
}

- (void)recall:(NSButton *)button { shot(button.tag, values); [self refresh]; }
- (void)togglePreview:(NSButton *)button { on = !on; [self refresh]; }
- (void)adjust:(NSSlider *)slider {
    int value = (int)round(slider.doubleValue);
    if (values[slider.tag] == value) return;
    values[slider.tag] = value;
    [self refresh];
}
@end

@interface Controller : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property (strong) NSWindow *window;
@end
@implementation Controller
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSRect rect = NSMakeRect(0, 0, 990, 660);
    self.window = [[NSWindow alloc] initWithContentRect:rect
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskResizable |
                  NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    self.window.releasedWhenClosed = NO;
    self.window.title = @"Open 360 — AppKit";
    self.window.delegate = self;
    self.window.contentMinSize = NSMakeSize(780, 500);
    self.window.contentView = [[Panel alloc] initWithFrame:rect];
    [self.window center];
    [self.window makeKeyAndOrderFront:nil];
    [NSApp activate];
}
- (void)windowWillClose:(NSNotification *)note {
    self.window = nil;
    NSTimeInterval delay = [NSProcessInfo.processInfo.arguments containsObject:@"--bench"] ? 5 : 0;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay * NSEC_PER_SEC),
                   dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        app.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
        NSMenu *bar = [NSMenu new];
        NSMenu *menu = [NSMenu new];
        [menu addItemWithTitle:@"Close" action:@selector(performClose:) keyEquivalent:@"w"];
        [menu addItemWithTitle:@"Quit Open 360" action:@selector(terminate:) keyEquivalent:@"q"];
        [bar addItemWithTitle:@"Open 360" action:nil keyEquivalent:@""].submenu = menu;
        app.mainMenu = bar;
        Controller *controller = [Controller new];
        app.delegate = controller;
        [app run];
        app.delegate = nil;
        (void)controller.window;
    }
}
