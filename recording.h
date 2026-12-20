// Feed Media Foundation's H.264 writer from the existing DirectShow graph.
// The SDK no longer ships qedit.h. Declare the Sample Grabber COM ABI here.
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>

static const GUID grabberClass = {0xc1f400a0,0x3f08,0x11d3,{0x9f,0x0b,0x00,0x60,0x08,0x03,0x9e,0x37}};
static const GUID grabberId = {0x6b652fff,0x11fe,0x4fce,{0x92,0xad,0x02,0x66,0xb5,0xd7,0xc7,0x8f}};
static const GUID callbackId = {0x0579154a,0x2b53,0x4994,{0xb0,0xd0,0xe7,0x73,0x14,0x8e,0xff,0x85}};
struct SampleCallback : IUnknown {
  virtual HRESULT STDMETHODCALLTYPE SampleCB(double, IMediaSample *) = 0;
  virtual HRESULT STDMETHODCALLTYPE BufferCB(double, BYTE *, long) = 0;
};
struct Grabber : IUnknown {
  virtual HRESULT STDMETHODCALLTYPE SetOneShot(BOOL) = 0;
  virtual HRESULT STDMETHODCALLTYPE SetMediaType(const AM_MEDIA_TYPE *) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetConnectedMediaType(AM_MEDIA_TYPE *) = 0;
  virtual HRESULT STDMETHODCALLTYPE SetBufferSamples(BOOL) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetCurrentBuffer(long *, long *) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetCurrentSample(IMediaSample **) = 0;
  virtual HRESULT STDMETHODCALLTYPE SetCallback(SampleCallback *, long) = 0;
};

#include <cstdio>
#include <mmsystem.h>
#include <mmddk.h>

// Resolve saved endpoint IDs each time. waveIn device indices change when
// plugging or unplugging a USB microphone. Enumeration never opens a stream.
struct MicInfo {
  char id[4096], name[4 * MAXPNAMELEN];

  bool read(UINT index) {
    WAVEINCAPSW caps = {};
    if (waveInGetDevCapsW(index, &caps, sizeof(caps)) != MMSYSERR_NOERROR ||
        !WideCharToMultiByte(CP_UTF8, 0, caps.szPname, -1, name, sizeof(name),
                             nullptr, nullptr))
      return false;
    wchar_t path[1024] = {};
    DWORD bytes = 0;
    HWAVEIN device = (HWAVEIN)(UINT_PTR)index;
    if (waveInMessage(device, DRV_QUERYDEVICEINTERFACESIZE, (DWORD_PTR)&bytes, 0) == 0 &&
        bytes > 0 && bytes <= sizeof(path) &&
        waveInMessage(device, DRV_QUERYDEVICEINTERFACE, (DWORD_PTR)path, bytes) == 0 &&
        path[0] && WideCharToMultiByte(CP_UTF8, 0, path, -1, id, sizeof(id),
                                       nullptr, nullptr))
      return true;
    // Some legacy drivers have no interface path. Include the name so
    // changing the device at this index cannot silently select another input.
    return snprintf(id, sizeof(id), "%u:%s", index, name) > 0;
  }
};

extern "C" void microphones(void *context,
                           void (*emit)(void *, const char *, const char *)) {
  UINT count = waveInGetNumDevs();
  MicInfo info;
  for (UINT i = 0; i < count; ++i)
    if (info.read(i)) emit(context, info.id, info.name);
}

// Poll completed 10 ms packets on the existing video callback. The wave API
// handles shared-mode format conversion. There is no second writer thread or
// callback into a camera that may already have been dropped.
struct Microphone {
  static constexpr DWORD frames = 480;
  static constexpr UINT capacity = 50;
  HWAVEIN input = nullptr;
  WAVEHDR headers[capacity] = {};
  short pcm[capacity][frames];
  UINT next = 0;

  void close() {
    if (!input) return;
    waveInReset(input);
    for (auto &h : headers)
      if (h.dwFlags & WHDR_PREPARED) waveInUnprepareHeader(input, &h, sizeof(h));
    waveInClose(input);
    input = nullptr;
  }

  bool run() {
    next = 0;
    for (auto &h : headers)
      if (waveInAddBuffer(input, &h, sizeof(h)) != 0) return false;
    return waveInStart(input) == 0;
  }

  bool open(const char *id, bool paused) {
    UINT device = WAVE_MAPPER;
    if (*id) {
      MicInfo info;
      UINT count = waveInGetNumDevs();
      for (UINT i = 0; i < count; ++i) {
        if (info.read(i) && strcmp(info.id, id) == 0) {
          device = i;
          break;
        }
      }
      if (device == WAVE_MAPPER) return false;
    }
    WAVEFORMATEX fmt = {WAVE_FORMAT_PCM, 1, 48000, 96000, 2, 16, 0};
    if (waveInOpen(&input, device, &fmt, 0, 0, CALLBACK_NULL) != 0) {
      input = nullptr;
      return false;
    }
    for (UINT i = 0; i < capacity; ++i) {
      auto &h = headers[i];
      h = {};
      h.lpData = (LPSTR)pcm[i];
      h.dwBufferLength = sizeof(pcm[i]);
      if (waveInPrepareHeader(input, &h, sizeof(h)) != 0) return false;
    }
    return paused || run();
  }

  void read(short *dest) {
    auto &h = headers[next];
    if (!input || !(h.dwFlags & WHDR_DONE)) return;
    memcpy(dest, h.lpData, std::min<DWORD>(h.dwBytesRecorded, h.dwBufferLength));
    if (waveInAddBuffer(input, &h, sizeof(h)) != 0) close();
    next = (next + 1) % capacity;
  }
};

struct Recorder : SampleCallback {
  Ref<Grabber> grabber;
  Ref<IMFSinkWriter> writer;
  DWORD stream = 0, bytes = 0;
  LONGLONG first = 0, duration = 0;
  Microphone mic;
  DWORD audio = 0;
  LONGLONG audio_time = 0, end = 0;
  bool failed = false, paused = false, resuming = false;
  SRWLOCK lock = SRWLOCK_INIT;

  // Embedded in Camera. Its graph is stopped and released before destruction.
  ULONG STDMETHODCALLTYPE AddRef() override { return 2; }
  ULONG STDMETHODCALLTYPE Release() override { return 1; }
  HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void **out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (id != IID_IUnknown && id != callbackId) return E_NOINTERFACE;
    *out = static_cast<SampleCallback *>(this);
    AddRef();
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE SampleCB(double, IMediaSample *) override { return E_NOTIMPL; }
  HRESULT STDMETHODCALLTYPE BufferCB(double seconds, BYTE *data, long size) override {
    AcquireSRWLockExclusive(&lock);
    if (writer.p && !failed && !paused) {
      LONGLONG now = (LONGLONG)(seconds * 10000000.);
      // Rebase the first frame after a pause directly onto the previous
      // frame's end. No wall-clock time from the pause reaches either track.
      if (end == 0 || resuming || now - first <= end - duration)
        first = now - end;
      resuming = false;
      LONGLONG time = now - first;
      failed = size < 0 || (DWORD)size != bytes ||
               !audio_until(time) || !append(stream, time, duration, data, bytes);
      if (!failed) end = time + duration;
    }
    ReleaseSRWLockExclusive(&lock);
    return S_OK;
  }

  bool append(DWORD track, LONGLONG timestamp, LONGLONG span,
              const void *data, DWORD size) {
    Ref<IMFMediaBuffer> buffer;
    Ref<IMFSample> sample;
    BYTE *dest = nullptr;
    if (FAILED(MFCreateMemoryBuffer(size, &buffer.p)) ||
        FAILED(buffer->Lock(&dest, nullptr, nullptr))) return false;
    memcpy(dest, data, size);
    return SUCCEEDED(buffer->Unlock()) &&
           SUCCEEDED(buffer->SetCurrentLength(size)) &&
           SUCCEEDED(MFCreateSample(&sample.p)) &&
           SUCCEEDED(sample->AddBuffer(buffer.p)) &&
           SUCCEEDED(sample->SetSampleTime(timestamp)) &&
           SUCCEEDED(sample->SetSampleDuration(span)) &&
           SUCCEEDED(writer->WriteSample(track, sample.p));
  }

  bool setup_audio() {
    Ref<IMFMediaType> out, in;
    if (FAILED(MFCreateMediaType(&out.p)) || FAILED(MFCreateMediaType(&in.p)))
      return false;
    for (auto t : {out.p, in.p}) {
      if (FAILED(t->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Audio)) ||
          FAILED(t->SetUINT32(MF_MT_AUDIO_NUM_CHANNELS, 1)) ||
          FAILED(t->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE, 16)) ||
          FAILED(t->SetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000)))
        return false;
    }
    return SUCCEEDED(out->SetGUID(MF_MT_SUBTYPE, MFAudioFormat_AAC)) &&
           SUCCEEDED(out->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12000)) &&
           SUCCEEDED(writer->AddStream(out.p, &audio)) &&
           SUCCEEDED(in->SetGUID(MF_MT_SUBTYPE, MFAudioFormat_PCM)) &&
           SUCCEEDED(in->SetUINT32(MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)) &&
           SUCCEEDED(in->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 96000)) &&
           SUCCEEDED(writer->SetInputMediaType(audio, in.p, nullptr));
  }

  // Keep the AAC track continuous even if muted, unplugged, or switching
  // devices. Packet times advance on the same timeline as the video.
  bool audio_until(LONGLONG until) {
    const LONGLONG packet = 100000; // 10 ms in Media Foundation units
    while (audio_time + packet <= until) {
      short pcm[Microphone::frames] = {};
      mic.read(pcm);
      if (!append(audio, audio_time, packet, pcm, sizeof(pcm))) return false;
      audio_time += packet;
    }
    return true;
  }

  bool microphone(const char *id) {
    AcquireSRWLockExclusive(&lock);
    mic.close();
    bool ok = writer.p && (!id || mic.open(id, paused));
    if (!ok) mic.close();
    ReleaseSRWLockExclusive(&lock);
    return ok;
  }

  void pause(bool value) {
    AcquireSRWLockExclusive(&lock);
    if (writer.p && paused != value) {
      paused = value;
      // Throw away any in-flight sound before resuming.
      if (paused) {
        if (!failed) failed = !audio_until(end);
        if (mic.input) waveInReset(mic.input);
      } else {
        if (mic.input && !mic.run()) mic.close();
        resuming = true;
      }
    }
    ReleaseSRWLockExclusive(&lock);
  }

  bool attach(IGraphBuilder *graph, IBaseFilter *filter) {
    AM_MEDIA_TYPE rgb = {};
    rgb.majortype = MEDIATYPE_Video;
    rgb.subtype = MEDIASUBTYPE_RGB32;
    rgb.formattype = FORMAT_VideoInfo;
    return SUCCEEDED(filter->QueryInterface(grabberId, grabber.out())) &&
           SUCCEEDED(grabber->SetMediaType(&rgb)) &&
           SUCCEEDED(graph->AddFilter(filter, L"Recording"));
  }

  bool setup(const wchar_t *path, const VIDEOINFOHEADER &info) {
    LONG w = info.bmiHeader.biWidth, h = info.bmiHeader.biHeight;
    if (w <= 0 || h <= 0 || w > 8192 || h > 8192) return false;
    bytes = w*h*4;
    duration = info.AvgTimePerFrame > 0 ? info.AvgTimePerFrame : 333333;
    first = 0;
    failed = paused = resuming = false;
    audio_time = end = 0;
    Ref<IMFMediaType> out, in;
    if (FAILED(MFCreateSinkWriterFromURL(path, nullptr, nullptr, &writer.p)) ||
        FAILED(MFCreateMediaType(&out.p)) || FAILED(MFCreateMediaType(&in.p)))
      return false;
    for (auto type : {out.p, in.p}) {
      if (FAILED(type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video)) ||
          FAILED(type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive)) ||
          FAILED(MFSetAttributeSize(type, MF_MT_FRAME_SIZE, w, h)) ||
          FAILED(MFSetAttributeRatio(type, MF_MT_FRAME_RATE, 10000000, (UINT32)duration)) ||
          FAILED(MFSetAttributeRatio(type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1)))
        return false;
    }
    return SUCCEEDED(out->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264)) &&
           SUCCEEDED(out->SetUINT32(MF_MT_AVG_BITRATE, 8000000)) &&
           SUCCEEDED(writer->AddStream(out.p, &stream)) &&
           SUCCEEDED(in->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_RGB32)) &&
           SUCCEEDED(in->SetUINT32(MF_MT_DEFAULT_STRIDE, (UINT32)(-4*w))) &&
           SUCCEEDED(writer->SetInputMediaType(stream, in.p, nullptr)) &&
           setup_audio() && SUCCEEDED(writer->BeginWriting());
  }

  bool start(const char *path) {
    wchar_t file[32768];
    if (!grabber.p || writer.p ||
        !MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, file, 32768))
      return false;
    AM_MEDIA_TYPE mt = {};
    if (FAILED(grabber->GetConnectedMediaType(&mt))) return false;
    VIDEOINFOHEADER info = {};
    if (mt.formattype == FORMAT_VideoInfo && mt.cbFormat >= sizeof(info))
      memcpy(&info, mt.pbFormat, sizeof(info));
    CoTaskMemFree(mt.pbFormat);
    if (mt.pUnk) mt.pUnk->Release();
    if (FAILED(MFStartup(MF_VERSION))) return false;
    if (setup(file, info) && SUCCEEDED(grabber->SetCallback(this, 1))) return true;
    writer.reset();
    MFShutdown();
    return false;
  }

  bool stop() {
    if (!writer.p) return false;
    grabber->SetCallback(nullptr, 1);
    AcquireSRWLockExclusive(&lock);
    if (!failed && !paused) failed = !audio_until(end);
    mic.close();
    bool ok = SUCCEEDED(writer->Finalize()) && !failed && end > 0;
    writer.reset();
    ReleaseSRWLockExclusive(&lock);
    MFShutdown();
    return ok;
  }
};
