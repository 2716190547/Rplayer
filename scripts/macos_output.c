// 只查询指定进程的 CoreAudio 输出活动，不录制音频，也不更改系统音量。
#include <CoreAudio/CoreAudio.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    pid_t pid = atoi(argv[1]);
    if (pid <= 0) return 2;
    AudioObjectPropertyAddress process = {
        kAudioHardwarePropertyTranslatePIDToProcessObject,
        kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain
    };
    AudioObjectPropertyAddress output = {
        kAudioProcessPropertyIsRunningOutput,
        kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain
    };
    int played = 0, last = -1;
    for (int i = 0; i < 600 && kill(pid, 0) == 0; i++) {
        AudioObjectID id = 0;
        UInt32 value = 0, size = sizeof(id);
        OSStatus status = AudioObjectGetPropertyData(
            kAudioObjectSystemObject, &process, sizeof(pid), &pid, &size, &id);
        if (!status && id) {
            status = AudioObjectGetPropertyData(id, &output, 0, NULL, &size, &value);
            if (!status && last != (int)value) {
                printf("output=%u\n", value);
                last = value;
                played |= value;
            }
        }
        usleep(50000);
    }
    return !played;
}
