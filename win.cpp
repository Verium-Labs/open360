#include <algorithm>
#include <cmath>
#include <cstring>
#include <cwchar>
#include <dshow.h>
#include <ks.h>
#include <ksmedia.h>
#include <ksproxy.h>
#include <new>
#include <vidcap.h>
#include <windows.h>

template <class T> struct Ref {
  T *p = nullptr;
  ~Ref() { reset(); }
  void reset() {
    if (p)
      p->Release();
    p = nullptr;
  }
  T *operator->() { return p; }
  void **out() { return (void **)&p; }
};
static const GUID topology = {
    0x720d4ac0, 0x7533, 0x11d0, {0xa5, 0xd6, 0x28, 0xdb, 0x04, 0xc1, 0, 0}};
static const GUID control = {STATIC_IID_IKsControl};
static const GUID linkXu = {0xfaf1672d,
                            0xb71b,
                            0x4793,
                            {0x8c, 0x91, 0x7b, 0x1c, 0x9b, 0x7f, 0x95, 0xf8}};
#include "recording.h"

struct Camera {
  Recorder recorder;
  Ref<IBaseFilter> source;
  Ref<IAMCameraControl> ct;
  Ref<IAMVideoProcAmp> pu;
  Ref<IKsControl> ks;
  Ref<IKsTopologyInfo> topo;
  Ref<IGraphBuilder> graph;
  Ref<IMediaControl> run;
  Ref<IVideoWindow> video;
  Ref<IPin> previewPin;
  Ref<IAMVideoControl> previewControl;
  long originalMode = 0;
  bool init = false;
  bool mirror(bool enabled) {
    if (!video.p || !previewPin.p || !previewControl.p) return false;
    long mode;
    if (FAILED(previewControl->GetMode(previewPin.p, &mode))) return false;
    long next = enabled ? mode | VideoControlFlag_FlipHorizontal
                        : mode & ~VideoControlFlag_FlipHorizontal;
    return mode == next || SUCCEEDED(previewControl->SetMode(previewPin.p, next));
  }
  ~Camera() { stop(); }
  void stop() {
    recorder.stop();
    recorder.grabber.reset();
    if (previewControl.p) {
      mirror((originalMode & VideoControlFlag_FlipHorizontal) != 0);
      previewControl.reset();
    }
    previewPin.reset();
    if (run.p)
      run->Stop();
    if (video.p) {
      video->put_Visible(OAFALSE);
      video->put_Owner(0);
    }
    if (graph.p && source.p)
      graph->RemoveFilter(source.p);
    video.reset();
    run.reset();
    graph.reset();
  }
  bool find(unsigned wanted, unsigned *actual, unsigned *ids, int capacity) {
    auto hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    init = SUCCEEDED(hr);
    Ref<ICreateDevEnum> dev;
    if (FAILED(CoCreateInstance(CLSID_SystemDeviceEnum, nullptr,
                                CLSCTX_INPROC_SERVER, IID_ICreateDevEnum,
                                dev.out())))
      return false;
    Ref<IEnumMoniker> list;
    if (dev->CreateClassEnumerator(CLSID_VideoInputDeviceCategory, &list.p,
                                   0) != S_OK)
      return false;
    while (true) {
      Ref<IMoniker> m;
      if (list->Next(1, &m.p, nullptr) != S_OK)
        return false;
      Ref<IPropertyBag> props;
      if (FAILED(m->BindToStorage(nullptr, nullptr, IID_IPropertyBag,
                                  props.out())))
        continue;
      VARIANT v;
      VariantInit(&v);
      bool match = false;
      unsigned id = 2166136261u;
      if (SUCCEEDED(props->Read(L"DevicePath", &v, nullptr)) &&
          v.vt == VT_BSTR) {
        CharLowerBuffW(v.bstrVal, SysStringLen(v.bstrVal));
        match = wcsstr(v.bstrVal, L"vid_2e1a&pid_4c01") != nullptr;
        // A persistent opaque slot identifier for this DirectShow device path.
        for (auto p = v.bstrVal; *p; ++p)
          id = (id ^ *p) * 16777619u;
        if (!id)
          id = 1;
      }
      VariantClear(&v);
      if (!match || (wanted && wanted != id))
        continue;
      if (ids) {
        if (capacity > 0) {
          *ids++ = id;
          --capacity;
        }
        continue;
      }
      *actual = id;
      if (FAILED(
              m->BindToObject(nullptr, nullptr, IID_IBaseFilter, source.out())))
        return false;
      source->QueryInterface(IID_IAMCameraControl, ct.out());
      source->QueryInterface(IID_IAMVideoProcAmp, pu.out());
      source->QueryInterface(control, ks.out());
      source->QueryInterface(topology, topo.out());
      return true;
    }
  }
  bool xu(bool write, int sel, void *data, int n) {
    DWORD count = 0;
    if (!ks.p || !topo.p || FAILED(topo->get_NumNodes(&count)))
      return false;
    for (DWORD i = 0; i < count; i++) {
      GUID g;
      if (FAILED(topo->get_NodeType(i, &g)) || g != KSNODETYPE_DEV_SPECIFIC)
        continue;
      KSP_NODE prop = {};
      prop.Property.Set = linkXu;
      prop.Property.Id = sel;
      prop.NodeId = i;
      prop.Property.Flags = KSPROPERTY_TYPE_TOPOLOGY |
                            (write ? KSPROPERTY_TYPE_SET : KSPROPERTY_TYPE_GET);
      ULONG done = 0;
      if (SUCCEEDED(
              ks->KsProperty(&prop.Property, sizeof(prop), data, n, &done)) &&
          (write || done == (ULONG)n))
        return true;
    }
    return false;
  }
  template <class T>
  bool field(T *p, long id, bool write, long &value, bool toggle = false) {
    if (!p)
      return false;
    long current = 0, flags = 0;
    if (FAILED(p->Get(id, &current, &flags)))
      return false;
    if (!write) {
      value = toggle ? (flags & 1) : current;
      return true;
    }
    if (toggle)
      return SUCCEEDED(p->Set(id, current, value ? 1 : 2));
    long a, b, step, d, f;
    if (SUCCEEDED(p->GetRange(id, &a, &b, &step, &d, &f)) && step > 0) {
      value = a + lround(double(value - a) / step) * step;
      if (value < a)
        value = a;
      if (value > b)
        value = b;
    }
    return SUCCEEDED(p->Set(id, value, 2));
  }
  bool io(bool write, int unit, int sel, void *data, int n) {
    if (unit == 9 && xu(write, sel, data, n))
      return true;
    if ((unit == 1 && sel == 13) || (unit == 9 && sel == 26)) {
      int a[2] = {};
      memcpy(a, data, 8);
      long pan = lround(a[0] / 3600.), tilt = lround(a[1] / 3600.);
      if (!field(ct.p, CameraControl_Pan, write, pan) ||
          !field(ct.p, CameraControl_Tilt, write, tilt))
        return false;
      if (!write) {
        a[0] = tilt * 3600;
        a[1] = pan * 3600;
        memcpy(data, a, 8);
      }
      return true;
    }
    if (n > 2)
      return false;
    long v = 0;
    memcpy(&v, data, n);
    bool ok = false;
    if (unit == 1)
      ok = field(ct.p, sel == 11 ? CameraControl_Zoom : CameraControl_Focus,
                 write, v, sel == 8);
    if (unit == 5) {
      long id = sel == 2   ? VideoProcAmp_Brightness
                : sel == 3 ? VideoProcAmp_Contrast
                : sel == 7 ? VideoProcAmp_Saturation
                : sel == 8 ? VideoProcAmp_Sharpness
                           : VideoProcAmp_WhiteBalance;
      if (sel == 5 && ks.p) {
        KSPROPERTY_VIDEOPROCAMP_S p = {};
        p.Property.Set = PROPSETID_VIDCAP_VIDEOPROCAMP;
        p.Property.Id = KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY;
        p.Property.Flags = write ? KSPROPERTY_TYPE_SET : KSPROPERTY_TYPE_GET;
        p.Value = v;
        p.Flags = 2;
        ULONG done;
        ok = SUCCEEDED(
            ks->KsProperty(&p.Property, sizeof(p), &p, sizeof(p), &done));
        v = p.Value;
      } else if (sel != 5)
        ok = field(pu.p, id, write, v, sel == 11);
    }
    if (ok && !write)
      memcpy(data, &v, n);
    return ok;
  }
  bool configure(ICaptureGraphBuilder2 *builder, unsigned height, unsigned fps) {
    Ref<IAMStreamConfig> config;
    // DirectShow inserts a Smart Tee when there is no dedicated preview pin.
    if (FAILED(builder->FindInterface(&PIN_CATEGORY_PREVIEW, &MEDIATYPE_Video,
                                      source.p, IID_IAMStreamConfig, config.out())) &&
        FAILED(builder->FindInterface(&PIN_CATEGORY_CAPTURE, &MEDIATYPE_Video,
                                      source.p, IID_IAMStreamConfig, config.out())))
      return false;
    int count = 0, bytes = 0;
    VIDEO_STREAM_CONFIG_CAPS caps = {};
    if (FAILED(config->GetNumberOfCapabilities(&count, &bytes)) ||
        bytes != sizeof(caps))
      return false;
    const LONGLONG interval = 10000000 / fps;
    for (int i = 0; i < count; ++i) {
      AM_MEDIA_TYPE *type = nullptr;
      if (config->GetStreamCaps(i, &type, (BYTE *)&caps) != S_OK || !type)
        continue;
      bool applied = false;
      if (type->formattype == FORMAT_VideoInfo && type->pbFormat &&
          type->cbFormat >= sizeof(VIDEOINFOHEADER)) {
        auto info = (VIDEOINFOHEADER *)type->pbFormat;
        if (info->bmiHeader.biWidth == (LONG)(height * 16 / 9) &&
            std::abs(info->bmiHeader.biHeight) == (LONG)height &&
            caps.MinFrameInterval <= interval + 500 &&
            caps.MaxFrameInterval >= interval - 500) {
          info->AvgTimePerFrame = std::max<LONGLONG>(caps.MinFrameInterval,
              std::min<LONGLONG>(caps.MaxFrameInterval, interval));
          applied = config->SetFormat(type) == S_OK;
        }
      }
      CoTaskMemFree(type->pbFormat);
      if (type->pUnk) type->pUnk->Release();
      CoTaskMemFree(type);
      if (applied) return true;
    }
    return false;
  }
  bool start(HWND owner, unsigned height, unsigned fps, bool capture = true) {
    Ref<IBaseFilter> filter;
    Ref<ICaptureGraphBuilder2> builder;
    if (FAILED(CoCreateInstance(CLSID_FilterGraph, nullptr,
                                CLSCTX_INPROC_SERVER, IID_IGraphBuilder,
                                graph.out())) ||
        FAILED(CoCreateInstance(CLSID_CaptureGraphBuilder2, nullptr,
                                CLSCTX_INPROC_SERVER, IID_ICaptureGraphBuilder2,
                                builder.out())) ||
        FAILED(builder->SetFiltergraph(graph.p)) ||
        FAILED(graph->AddFilter(source.p, L"Link")) ||
        !configure(builder.p, height, fps))
      return false;
    if (capture && SUCCEEDED(CoCreateInstance(grabberClass, nullptr,
          CLSCTX_INPROC_SERVER, IID_IBaseFilter, filter.out())) &&
        recorder.attach(graph.p, filter.p)) {
      if (FAILED(builder->RenderStream(&PIN_CATEGORY_PREVIEW, &MEDIATYPE_Video,
                                       source.p, filter.p, nullptr))) {
        // Preserve the plain preview on hosts without an RGB converter.
        stop();
        builder.reset();
        filter.reset();
        return start(owner, height, fps, false);
      }
    } else {
      recorder.grabber.reset();
      if (FAILED(builder->RenderStream(&PIN_CATEGORY_PREVIEW, &MEDIATYPE_Video,
                                      source.p, nullptr, nullptr))) return false;
    }
    if (FAILED(graph->QueryInterface(IID_IVideoWindow, video.out())) ||
        FAILED(graph->QueryInterface(IID_IMediaControl, run.out())))
      return false;
    // Only touch a dedicated preview pin. Capture pins may feed other clients.
    long caps = 0;
    if (FAILED(builder->FindPin(source.p, PINDIR_OUTPUT, &PIN_CATEGORY_PREVIEW,
                                &MEDIATYPE_Video, FALSE, 0, &previewPin.p)) ||
        FAILED(source->QueryInterface(IID_IAMVideoControl, previewControl.out())) ||
        FAILED(previewControl->GetCaps(previewPin.p, &caps)) ||
        !(caps & VideoControlFlag_FlipHorizontal) ||
        FAILED(previewControl->GetMode(previewPin.p, &originalMode))) {
      previewControl.reset();
      previewPin.reset();
    }
    video->put_AutoShow(OAFALSE);
    if (FAILED(video->put_Owner((OAHWND)owner)))
      return false;
    video->put_WindowStyle(WS_CHILD | WS_CLIPSIBLINGS);
    video->SetWindowPosition(0, 0, 1, 1);
    return SUCCEEDED(run->Run()) && SUCCEEDED(video->put_Visible(OATRUE));
  }
};
extern "C" {
void camera_close(Camera *c) {
  bool init = c->init;
  c->~Camera();
  HeapFree(GetProcessHeap(), 0, c);
  if (init)
    CoUninitialize();
}
void camera_ids(unsigned *ids, int capacity) {
  Camera probe;
  probe.find(0, nullptr, ids, capacity);
  if (probe.init)
    CoUninitialize();
}
Camera *camera_open(unsigned wanted, unsigned *actual) {
  void *storage = HeapAlloc(GetProcessHeap(), 0, sizeof(Camera));
  if (!storage)
    return nullptr;
  auto c = new (storage) Camera;
  if (c->find(wanted, actual, nullptr, 0))
    return c;
  camera_close(c);
  return nullptr;
}
int transfer(Camera *c, int w, int u, int s, void *d, int n) {
  return !c->io(w, u, s, d, n);
}
int preview_start(Camera *c, void *w, unsigned height, unsigned fps) {
  DWORD pid = 0;
  if (!GetWindowThreadProcessId((HWND)w, &pid) || pid != GetCurrentProcessId())
    return 1;
  if (c->start((HWND)w, height, fps))
    return 0;
  c->stop();
  return 1;
}
int recording_start(Camera *c, const char *path) { return c->recorder.start(path); }
int recording_mic(Camera *c, const char *id) { return c->recorder.microphone(id); }
void recording_pause(Camera *c, int paused) { c->recorder.pause(paused != 0); }
int recording_stop(Camera *c) { return c->recorder.stop(); }
void preview_stop(Camera *c) { c->stop(); }
int preview_initial_mirror(Camera *c) {
  return c->previewControl.p && (c->originalMode & VideoControlFlag_FlipHorizontal);
}
int preview_mirror(Camera *c, int enabled) {
  return c->mirror(enabled != 0);
}
void preview_size(Camera *c, int *width, int *height) {
  Ref<IBasicVideo> v;
  long w, h;
  if (c->graph.p && SUCCEEDED(c->graph->QueryInterface(IID_IBasicVideo, v.out())) &&
      SUCCEEDED(v->GetVideoSize(&w, &h))) {
    *width = w;
    *height = h;
  }
}
void preview_rect(Camera *c, int x, int y, int w, int h) {
  if (c->video.p) {
    long a = w, b = h;
    Ref<IBasicVideo> v;
    if (SUCCEEDED(c->graph->QueryInterface(IID_IBasicVideo, v.out())))
      v->GetVideoSize(&a, &b);
    if (a <= 0 || b <= 0)
      return;
    int dw = std::min<int>(w, h * a / b), dh = std::min<int>(h, w * b / a);
    c->video->SetWindowPosition(x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
  }
}
}
// Take one DIB from the existing DirectShow renderer and resume immediately.
extern "C" int thumbnail(Camera *c,unsigned char *dest,int capacity,int){
 Ref<IBasicVideo> video;
 if(!c->graph.p||!c->run.p||FAILED(c->graph->QueryInterface(IID_IBasicVideo,video.out())))return 0;
 if(FAILED(c->run->Pause()))return 0;
 OAFilterState state;c->run->GetState(500,&state);
 long n=0;int result=0;
 if(SUCCEEDED(video->GetCurrentImage(&n,nullptr)) && n>=40 && n<=capacity-16){
 auto data=dest+16;
 if(SUCCEEDED(video->GetCurrentImage(&n,(long*)data))&&n>=40&&n<=capacity-16){
 auto h=(BITMAPINFOHEADER*)data;
 if(h->biSize==40 && (h->biBitCount==24||h->biBitCount==32) &&
 (h->biCompression==BI_RGB||h->biCompression==BI_BITFIELDS)){
 BITMAPFILEHEADER f={};f.bfType=0x4d42;f.bfSize=n+14;f.bfOffBits=54+(h->biCompression==BI_BITFIELDS?12:0);
 memmove(dest+14,data,n);memcpy(dest,&f,14);result=n+14;
 }}}
 c->run->Run();return result;
}
