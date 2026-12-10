#ifdef __EMSCRIPTEN__
#include <emscripten.h>
#include <stdint.h>

extern void voodoo_http_complete(uintptr_t request_id, int status, const char *body, int success);

EM_JS(void, voodoo_emscripten_http_fetch,
      (const char *method_ptr,
       const char *url_ptr,
       const char *body_ptr,
       const char *content_type_ptr,
       uintptr_t request_id,
       unsigned int timeout_ms), {
    const method = UTF8ToString(method_ptr);
    const url = UTF8ToString(url_ptr);
    const body = UTF8ToString(body_ptr);
    const contentType = UTF8ToString(content_type_ptr);

    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), timeout_ms);
    const options = {
        method: method,
        headers: {},
        signal: controller.signal
    };

    if (contentType.length > 0 && method !== "GET" && method !== "HEAD") {
        options.headers["Content-Type"] = contentType;
    }
    if (method !== "GET" && method !== "HEAD") {
        options.body = body;
    }

    const complete = (status, message, success) => {
        const size = lengthBytesUTF8(message) + 1;
        const messagePtr = _malloc(size);
        if (!messagePtr) {
            _voodoo_http_complete_from_js(request_id, status, 0, success ? 1 : 0);
            return;
        }
        stringToUTF8(message, messagePtr, size);
        _voodoo_http_complete_from_js(request_id, status, messagePtr, success ? 1 : 0);
        _free(messagePtr);
    };

    Promise.resolve()
        .then(() => fetch(url, options))
        .then(async response => {
            const text = await response.text();
            complete(response.status, text, response.ok);
        })
        .catch(error => {
            const message = error && error.name === "AbortError"
                ? "HTTP request timed out after " + timeout_ms + " ms"
                : String(error);
            complete(0, message, false);
        })
        .finally(() => clearTimeout(timeout));
});

EMSCRIPTEN_KEEPALIVE
void voodoo_http_complete_from_js(uintptr_t request_id, int status,
                                  const char *body, int success) {
    voodoo_http_complete(request_id, status, body, success);
}
#endif
