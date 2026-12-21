// GregCamSettings - richieste UVC dirette su macOS via IOKit.
//
// Per ogni dispositivo USB cerchiamo l'interfaccia Video Control
// (classe 14, sottoclasse 1), leggiamo dal descrittore di configurazione
// gli id del Camera Terminal e della Processing Unit, e mandiamo le
// richieste di classe (GET_CUR, SET_CUR, GET_MIN...) sul pipe di controllo
// dell'interfaccia. Non serve aprire il dispositivo in esclusiva, quindi
// funziona anche mentre FaceTime o Zoom stanno usando la camera.

#include "uvc_macos.h"

#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOCFPlugIn.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/usb/IOUSBLib.h>
#include <stdio.h>
#include <string.h>

#define UVC_CC_VIDEO 0x0E
#define UVC_SC_VIDEOCONTROL 0x01
#define UVC_CS_INTERFACE 0x24
#define UVC_VC_INPUT_TERMINAL 0x02
#define UVC_VC_PROCESSING_UNIT 0x05
#define UVC_ITT_CAMERA 0x0201

typedef struct {
    uint8_t interface_number;
    uint8_t camera_terminal_id;
    uint8_t processing_unit_id;
} uvc_ids;

static mach_port_t main_port(void) {
#if defined(MAC_OS_VERSION_12_0) && MAC_OS_X_VERSION_MAX_ALLOWED >= MAC_OS_VERSION_12_0
    return kIOMainPortDefault;
#else
    return kIOMasterPortDefault;
#endif
}

static IOUSBDeviceInterface **device_interface(io_service_t service) {
    IOCFPlugInInterface **plugin = NULL;
    SInt32 score = 0;
    if (IOCreatePlugInInterfaceForService(service, kIOUSBDeviceUserClientTypeID,
                                          kIOCFPlugInInterfaceID, &plugin, &score) != kIOReturnSuccess ||
        !plugin) {
        return NULL;
    }
    IOUSBDeviceInterface **dev = NULL;
    (*plugin)->QueryInterface(plugin, CFUUIDGetUUIDBytes(kIOUSBDeviceInterfaceID), (LPVOID *)&dev);
    IODestroyPlugInInterface(plugin);
    return dev;
}

// Scorre il descrittore di configurazione e trova gli id UVC.
static int parse_config(IOUSBDeviceInterface **dev, uvc_ids *out) {
    IOUSBConfigurationDescriptorPtr cfg = NULL;
    if ((*dev)->GetConfigurationDescriptorPtr(dev, 0, &cfg) != kIOReturnSuccess || !cfg) {
        return 0;
    }
    const uint8_t *p = (const uint8_t *)cfg;
    uint16_t total = USBToHostWord(cfg->wTotalLength);
    int in_vc = 0, found = 0;
    memset(out, 0, sizeof(*out));
    for (uint16_t off = 0; off + 2 <= total;) {
        uint8_t len = p[off], type = p[off + 1];
        if (len < 2 || off + len > total) break;
        if (type == kUSBInterfaceDesc && len >= 9) {
            in_vc = (p[off + 5] == UVC_CC_VIDEO && p[off + 6] == UVC_SC_VIDEOCONTROL);
            if (in_vc && !found) {
                out->interface_number = p[off + 2];
                found = 1;
            }
        } else if (in_vc && type == UVC_CS_INTERFACE && len >= 4) {
            uint8_t subtype = p[off + 2];
            if (subtype == UVC_VC_INPUT_TERMINAL && len >= 8) {
                uint16_t term = (uint16_t)(p[off + 4] | (p[off + 5] << 8));
                if (term == UVC_ITT_CAMERA && !out->camera_terminal_id) {
                    out->camera_terminal_id = p[off + 3];
                }
            } else if (subtype == UVC_VC_PROCESSING_UNIT && !out->processing_unit_id) {
                out->processing_unit_id = p[off + 3];
            }
        }
        off += len;
    }
    return found;
}

static void copy_string_prop(io_service_t service, CFStringRef key, char *buf, size_t size) {
    buf[0] = 0;
    CFTypeRef v = IORegistryEntrySearchCFProperty(service, kIOServicePlane, key, kCFAllocatorDefault,
                                                  kIORegistryIterateRecursively);
    if (v && CFGetTypeID(v) == CFStringGetTypeID()) {
        CFStringGetCString((CFStringRef)v, buf, (CFIndex)size, kCFStringEncodingUTF8);
    }
    if (v) CFRelease(v);
}

static uint32_t number_prop(io_service_t service, CFStringRef key) {
    uint32_t value = 0;
    CFTypeRef v = IORegistryEntryCreateCFProperty(service, key, kCFAllocatorDefault, 0);
    if (v && CFGetTypeID(v) == CFNumberGetTypeID()) {
        CFNumberGetValue((CFNumberRef)v, kCFNumberSInt32Type, &value);
    }
    if (v) CFRelease(v);
    return value;
}

int gc_list(gc_camera *out, int max) {
    // IOUSBHostDevice copre sia lo stack USB moderno sia quello vecchio.
    CFMutableDictionaryRef match = IOServiceMatching("IOUSBHostDevice");
    io_iterator_t it = 0;
    if (IOServiceGetMatchingServices(main_port(), match, &it) != kIOReturnSuccess) return -1;
    int n = 0;
    io_service_t service;
    while ((service = IOIteratorNext(it))) {
        if (n < max) {
            IOUSBDeviceInterface **dev = device_interface(service);
            uvc_ids ids;
            if (dev && parse_config(dev, &ids)) {
                gc_camera *c = &out[n];
                memset(c, 0, sizeof(*c));
                c->location = number_prop(service, CFSTR("locationID"));
                c->vendor_id = (uint16_t)number_prop(service, CFSTR("idVendor"));
                c->product_id = (uint16_t)number_prop(service, CFSTR("idProduct"));
                copy_string_prop(service, CFSTR("USB Product Name"), c->name, sizeof(c->name));
                if (!c->name[0]) copy_string_prop(service, CFSTR("kUSBProductString"), c->name, sizeof(c->name));
                copy_string_prop(service, CFSTR("USB Serial Number"), c->serial, sizeof(c->serial));
                c->camera_terminal_id = ids.camera_terminal_id;
                c->processing_unit_id = ids.processing_unit_id;
                c->interface_number = ids.interface_number;
                n++;
            }
            if (dev) (*dev)->Release(dev);
        }
        IOObjectRelease(service);
    }
    IOObjectRelease(it);
    return n;
}

// Trova l'interfaccia Video Control del dispositivo con questo locationID.
static IOUSBInterfaceInterface **open_vc_interface(uint32_t location, uvc_ids *ids) {
    CFMutableDictionaryRef match = IOServiceMatching("IOUSBHostDevice");
    io_iterator_t it = 0;
    if (IOServiceGetMatchingServices(main_port(), match, &it) != kIOReturnSuccess) return NULL;
    IOUSBInterfaceInterface **result = NULL;
    io_service_t service;
    while (!result && (service = IOIteratorNext(it))) {
        if (number_prop(service, CFSTR("locationID")) == location) {
            IOUSBDeviceInterface **dev = device_interface(service);
            if (dev && parse_config(dev, ids)) {
                IOUSBFindInterfaceRequest req = {
                    .bInterfaceClass = UVC_CC_VIDEO,
                    .bInterfaceSubClass = UVC_SC_VIDEOCONTROL,
                    .bInterfaceProtocol = kIOUSBFindInterfaceDontCare,
                    .bAlternateSetting = kIOUSBFindInterfaceDontCare,
                };
                io_iterator_t ifit = 0;
                if ((*dev)->CreateInterfaceIterator(dev, &req, &ifit) == kIOReturnSuccess) {
                    io_service_t ifservice = IOIteratorNext(ifit);
                    if (ifservice) {
                        IOCFPlugInInterface **plugin = NULL;
                        SInt32 score = 0;
                        if (IOCreatePlugInInterfaceForService(ifservice, kIOUSBInterfaceUserClientTypeID,
                                                              kIOCFPlugInInterfaceID, &plugin,
                                                              &score) == kIOReturnSuccess &&
                            plugin) {
                            (*plugin)->QueryInterface(plugin, CFUUIDGetUUIDBytes(kIOUSBInterfaceInterfaceID),
                                                      (LPVOID *)&result);
                            IODestroyPlugInInterface(plugin);
                        }
                        IOObjectRelease(ifservice);
                    }
                    IOObjectRelease(ifit);
                }
            }
            if (dev) (*dev)->Release(dev);
        }
        IOObjectRelease(service);
    }
    IOObjectRelease(it);
    return result;
}

int gc_request(uint32_t location, uint8_t request, uint8_t unit, uint8_t selector, void *data,
               uint16_t length) {
    uvc_ids ids;
    IOUSBInterfaceInterface **intf = open_vc_interface(location, &ids);
    if (!intf) return GC_ERR_NOT_FOUND;
    uint8_t unit_id = unit == GC_UNIT_CAMERA ? ids.camera_terminal_id : ids.processing_unit_id;
    if (!unit_id) {
        (*intf)->Release(intf);
        return GC_ERR_UNSUPPORTED;
    }
    int is_set = request == 0x01;
    IOUSBDevRequest req = {
        .bmRequestType = is_set ? USBmakebmRequestType(kUSBOut, kUSBClass, kUSBInterface)
                                : USBmakebmRequestType(kUSBIn, kUSBClass, kUSBInterface),
        .bRequest = request,
        .wValue = (uint16_t)(selector << 8),
        .wIndex = (uint16_t)((unit_id << 8) | ids.interface_number),
        .wLength = length,
        .pData = data,
    };
    IOReturn r = (*intf)->ControlRequest(intf, 0, &req);
    (*intf)->Release(intf);
    if (r == kIOReturnSuccess) return GC_OK;
    if (r == kIOReturnNotPrivileged || r == kIOReturnNotPermitted) return GC_ERR_PERMISSION;
    if (r == kIOUSBPipeStalled) return GC_ERR_UNSUPPORTED;
    return GC_ERR_IO;
}

#define UVC_SC_VIDEOSTREAMING 0x02
#define UVC_VS_FORMAT_UNCOMPRESSED 0x04
#define UVC_VS_FRAME_UNCOMPRESSED 0x05
#define UVC_VS_FORMAT_MJPEG 0x06
#define UVC_VS_FRAME_MJPEG 0x07
#define UVC_VS_FORMAT_FRAME_BASED 0x10
#define UVC_VS_FRAME_FRAME_BASED 0x11

static uint32_t rd32(const uint8_t *p) { return (uint32_t)p[0] | (p[1] << 8) | (p[2] << 16) | ((uint32_t)p[3] << 24); }
static uint16_t rd16(const uint8_t *p) { return (uint16_t)(p[0] | (p[1] << 8)); }

int gc_modes(uint32_t location, gc_mode *out, int max) {
    CFMutableDictionaryRef match = IOServiceMatching("IOUSBHostDevice");
    io_iterator_t it = 0;
    if (IOServiceGetMatchingServices(main_port(), match, &it) != kIOReturnSuccess) return -1;
    int n = -1;
    io_service_t service;
    while (n < 0 && (service = IOIteratorNext(it))) {
        if (number_prop(service, CFSTR("locationID")) == location) {
            IOUSBDeviceInterface **dev = device_interface(service);
            IOUSBConfigurationDescriptorPtr cfg = NULL;
            if (dev && (*dev)->GetConfigurationDescriptorPtr(dev, 0, &cfg) == kIOReturnSuccess && cfg) {
                n = 0;
                const uint8_t *p = (const uint8_t *)cfg;
                uint16_t total = USBToHostWord(cfg->wTotalLength);
                int in_vs = 0;
                char fmt[8] = "";
                for (uint16_t off = 0; off + 2 <= total;) {
                    uint8_t len = p[off], type = p[off + 1];
                    if (len < 2 || off + len > total) break;
                    const uint8_t *d = p + off;
                    if (type == kUSBInterfaceDesc && len >= 9) {
                        in_vs = (d[5] == UVC_CC_VIDEO && d[6] == UVC_SC_VIDEOSTREAMING);
                    } else if (in_vs && type == UVC_CS_INTERFACE && len >= 3) {
                        uint8_t sub = d[2];
                        if (sub == UVC_VS_FORMAT_UNCOMPRESSED || sub == UVC_VS_FORMAT_FRAME_BASED) {
                            // Il GUID del formato inizia con il FourCC (offset 5).
                            if (len >= 9) {
                                memcpy(fmt, d + 5, 4);
                                fmt[4] = 0;
                            }
                        } else if (sub == UVC_VS_FORMAT_MJPEG) {
                            strcpy(fmt, "MJPG");
                        } else if ((sub == UVC_VS_FRAME_UNCOMPRESSED || sub == UVC_VS_FRAME_MJPEG ||
                                    sub == UVC_VS_FRAME_FRAME_BASED) && len >= 26 && n < max) {
                            gc_mode *m = &out[n++];
                            memset(m, 0, sizeof(*m));
                            m->width = rd16(d + 5);
                            m->height = rd16(d + 7);
                            int based = sub == UVC_VS_FRAME_FRAME_BASED;
                            uint8_t ivtype = based ? d[21] : d[25];
                            uint32_t best = 0;
                            if (ivtype == 0) {
                                if (len >= 30) best = rd32(d + 26); // continuo: intervallo minimo
                            } else {
                                for (int i = 0; i < ivtype && 26 + 4 * i + 4 <= len; i++) {
                                    uint32_t v = rd32(d + 26 + 4 * i);
                                    if (v && (!best || v < best)) best = v;
                                }
                            }
                            m->min_interval = best;
                            memcpy(m->format, fmt, sizeof(m->format));
                        }
                    }
                    off += len;
                }
            }
            if (dev) (*dev)->Release(dev);
        }
        IOObjectRelease(service);
    }
    IOObjectRelease(it);
    return n;
}
