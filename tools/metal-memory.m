// Isolate the cost of submitting Metal work from GPUI, windows and resizing.
#import <Metal/Metal.h>
#import <mach/mach.h>
#import <stdio.h>
#import <stdlib.h>
#import <unistd.h>

static void sample(const char *phase, id<MTLDevice> device) {
  task_vm_info_data_t vm = {};
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&vm, &count)
          != KERN_SUCCESS || count < TASK_VM_INFO_REV3_COUNT) {
    fprintf(stderr, "Graphics memory counters unavailable\n");
    exit(1);
  }
  const double mib = 1024.0 * 1024.0;
  printf("%-12s %10.2f %10.2f %10.2f\n", phase, vm.phys_footprint / mib,
         vm.ledger_tag_graphics_footprint / mib, device.currentAllocatedSize / mib);
}

int main(void) {
  @autoreleasepool {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue = [device newCommandQueue];
    MTLTextureDescriptor *desc = [MTLTextureDescriptor
        texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                    width:64 height:64 mipmapped:NO];
    desc.usage = MTLTextureUsageRenderTarget;
    id<MTLTexture> texture = [device newTextureWithDescriptor:desc];
    if (!queue || !texture) {
      fprintf(stderr, "Cannot create Metal queue or texture\n");
      return 1;
    }
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = texture;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;

    printf("%s (MiB)\n", device.name.UTF8String);
    printf("%-12s %10s %10s %10s\n", "Phase", "Footprint", "Graphics", "Metal");
    sleep(2);
    sample("Idle", device);
    for (int i = 1; i <= 60; i++) {
      @autoreleasepool {
        id<MTLCommandBuffer> buffer = [queue commandBuffer];
        id<MTLRenderCommandEncoder> encoder =
            [buffer renderCommandEncoderWithDescriptor:pass];
        if (!encoder) {
          fprintf(stderr, "Cannot encode Metal clear\n");
          return 1;
        }
        [encoder endEncoding];
        [buffer commit];
        [buffer waitUntilCompleted];
        if (buffer.status != MTLCommandBufferStatusCompleted) {
          NSLog(@"Metal clear failed %@", buffer.error);
          return 1;
        }
        if (i == 1 || i == 60)
          sample(i == 1 ? "Clear 1" : "Clear 60", device);
        usleep(16667);
      }
    }
    sleep(2);
    sample("Idle again", device);
  }
  return 0;
}
