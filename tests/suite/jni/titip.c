// needs: libandroid.so
// Names only libandroid as what it needs, as some libraries of Flutter plugins do: libc comes with it.
unsigned long strlen(const char *);
void *ALooper_forThread(void);
int Java_id_tinydroid_suite_Asli_titip(void *env, void *cls) { volatile const char *s = "tujuh77"; ALooper_forThread(); return (int)strlen((const char *)s); }

// An event is read once more after it has been given back, as some games do with one that the system keeps for itself.
int AInputQueue_getEvent(void *, void **), AInputQueue_preDispatchEvent(void *, void *), AInputEvent_getType(void *), AKeyEvent_getKeyCode(void *);
void AInputQueue_finishEvent(void *, void *, int);
int Java_id_tinydroid_suite_Asli_givenBack(void *env, void *cls, void *queue) {
    int n = 0;
    for (void *e; AInputQueue_getEvent(queue, &e) >= 0;) {
        if (!AInputQueue_preDispatchEvent(queue, e)) AInputQueue_finishEvent(queue, e, 1);
        n = n * 1000 + AInputEvent_getType(e) * 100 + AKeyEvent_getKeyCode(e);
    }
    return n;
}
