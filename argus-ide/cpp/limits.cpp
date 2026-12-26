// Called between fork and exec by a user-authorized, offline Cargo task.
#include <cstddef>
#include <cstdint>
#include <cerrno>
#include <unistd.h>
#include <fcntl.h>
#include <signal.h>
#include <sys/syscall.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <linux/landlock.h>
#include <linux/audit.h>
#include <linux/seccomp.h>
#include <linux/filter.h>
#include <linux/close_range.h>
namespace {
constexpr uint64_t read_access = LANDLOCK_ACCESS_FS_READ_FILE|LANDLOCK_ACCESS_FS_READ_DIR|LANDLOCK_ACCESS_FS_EXECUTE;
constexpr uint64_t write_access = LANDLOCK_ACCESS_FS_WRITE_FILE|LANDLOCK_ACCESS_FS_TRUNCATE|LANDLOCK_ACCESS_FS_MAKE_REG|LANDLOCK_ACCESS_FS_REMOVE_DIR|LANDLOCK_ACCESS_FS_REMOVE_FILE|LANDLOCK_ACCESS_FS_MAKE_DIR|LANDLOCK_ACCESS_FS_MAKE_SYM|LANDLOCK_ACCESS_FS_REFER;
int add(int fd,const char* path,uint64_t access){
    const int base=open(path,O_PATH|O_CLOEXEC);
    if(base<0)return -1;
    landlock_path_beneath_attr rule{};
    rule.parent_fd=base;rule.allowed_access=access;
    int r=syscall(SYS_landlock_add_rule,fd,LANDLOCK_RULE_PATH_BENEATH,&rule,0);
    close(base);return r;
}
#define DENY(n) BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,__NR_##n,0,1),BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EPERM)
const sock_filter denied[]={
    BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(seccomp_data,arch)),
    BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,AUDIT_ARCH_X86_64,1,0),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_KILL_PROCESS),
    BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(seccomp_data,nr)),
    BPF_JUMP(BPF_JMP|BPF_JGE|BPF_K,0x40000000,0,1),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EPERM),
    DENY(socket),DENY(connect),DENY(bind),DENY(accept),DENY(accept4),DENY(listen),
    DENY(ptrace),DENY(process_vm_readv),DENY(process_vm_writev),DENY(pidfd_getfd),
    DENY(mount),DENY(umount2),DENY(unshare),DENY(setns),DENY(io_uring_setup),DENY(bpf),
    DENY(keyctl),DENY(setsid),DENY(setpgid),DENY(kill),DENY(pidfd_send_signal),DENY(perf_event_open),
    DENY(tkill),DENY(rt_sigqueueinfo),DENY(rt_tgsigqueueinfo),DENY(reboot),DENY(chmod),DENY(fchmodat),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)
};
int limit(int what,rlim_t amount){
    rlimit prev;
    if(getrlimit(what,&prev))return -1;
    if(prev.rlim_max<amount)amount=prev.rlim_max;
    prev.rlim_cur=prev.rlim_max=amount;return setrlimit(what,&prev);
}
}
extern "C" int arg_lockdown(const char *work,const char *const *read_paths,size_t n,int parent) noexcept {
    if(prctl(PR_SET_PDEATHSIG,SIGKILL,0,0,0)||getppid()!=parent){errno=ECHILD;return -1;}
    if(prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0))return -1;
    if(syscall(SYS_close_range,3u,~0u,CLOSE_RANGE_CLOEXEC))return -1;
    if(limit(RLIMIT_AS,8ull<<30)||limit(RLIMIT_CPU,600)||limit(RLIMIT_CORE,0)||limit(RLIMIT_FSIZE,2ull<<30))return -1;
    if(syscall(SYS_landlock_create_ruleset,nullptr,0,LANDLOCK_CREATE_RULESET_VERSION)<3){errno=ENOTSUP;return -1;}
    landlock_ruleset_attr rules{};rules.handled_access_fs=(1ULL<<15)-1;
    int fd=syscall(SYS_landlock_create_ruleset,&rules,sizeof(uint64_t),0);
    if(fd<0)return -1;
    if(add(fd,work,read_access|write_access))return -1;
    for(size_t i=0;i<n;++i)if(add(fd,read_paths[i],read_access))return -1;
    if(add(fd,"/dev/null",LANDLOCK_ACCESS_FS_READ_FILE|LANDLOCK_ACCESS_FS_WRITE_FILE))return -1;
    if(add(fd,"/dev/urandom",LANDLOCK_ACCESS_FS_READ_FILE))return -1;
    if(syscall(SYS_landlock_restrict_self,fd,0))return -1;
    close(fd);
    sock_fprog program{static_cast<unsigned short>(sizeof(denied)/sizeof(denied[0])),const_cast<sock_filter*>(denied)};
    return prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&program,0,0);
}
namespace {
#define DENY_ONE(n) BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,__NR_##n,0,1),BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EPERM)
#define HEAD \
    BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(seccomp_data,arch)), \
    BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,AUDIT_ARCH_X86_64,1,0), \
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_KILL_PROCESS), \
    BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(seccomp_data,nr)), \
    BPF_JUMP(BPF_JMP|BPF_JGE|BPF_K,0x40000000,0,1), \
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EPERM), \
    DENY_ONE(process_vm_readv),DENY_ONE(process_vm_writev),DENY_ONE(pidfd_getfd),DENY_ONE(mount),DENY_ONE(umount2), \
    DENY_ONE(io_uring_setup),DENY_ONE(bpf),DENY_ONE(keyctl),DENY_ONE(perf_event_open),DENY_ONE(reboot),DENY_ONE(setns)
const sock_filter guarded[]={HEAD,BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)};
// Without a network only sockets between local programs can be opened.
const sock_filter alone[]={HEAD,
    BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,__NR_socket,1,0),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW),
    BPF_STMT(BPF_LD|BPF_W|BPF_ABS,offsetof(seccomp_data,args[0])),
    BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,1,1,0),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|EACCES),
    BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)};
int permit(int fd,const char* path,uint64_t access,uint64_t handled){
    const int base=open(path,O_PATH|O_CLOEXEC);
    // A place that does not exist needs no permission.
    if(base<0)return errno==ENOENT||errno==EACCES?0:-1;
    struct stat info{};
    if(fstat(base,&info)){close(base);return -1;}
    if(!S_ISDIR(info.st_mode))access&=LANDLOCK_ACCESS_FS_READ_FILE|LANDLOCK_ACCESS_FS_WRITE_FILE|LANDLOCK_ACCESS_FS_EXECUTE|LANDLOCK_ACCESS_FS_TRUNCATE;
    landlock_path_beneath_attr rule{};
    rule.parent_fd=base;rule.allowed_access=access&handled;
    const int r=syscall(SYS_landlock_add_rule,fd,LANDLOCK_RULE_PATH_BENEATH,&rule,0);
    close(base);return r;
}
}
// For commands of the project. They keep sessions and signals, but see and
// change only the named places, now and in everything they start.
extern "C" int arg_confine(const char* const* write,size_t w,const char* const* read,size_t r,int network) noexcept {
    if(prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0))return -1;
    const long version=syscall(SYS_landlock_create_ruleset,nullptr,0,LANDLOCK_CREATE_RULESET_VERSION);
    if(version<1){errno=ENOTSUP;return -1;}
    const uint64_t handled=(1ULL<<(version>=3?15:version==2?14:13))-1;
    landlock_ruleset_attr rules{};rules.handled_access_fs=handled;
    const int fd=syscall(SYS_landlock_create_ruleset,&rules,sizeof(uint64_t),0);
    if(fd<0)return -1;
    const uint64_t change=write_access|LANDLOCK_ACCESS_FS_MAKE_SOCK|LANDLOCK_ACCESS_FS_MAKE_FIFO;
    for(size_t i=0;i<w;++i)if(permit(fd,write[i],read_access|change,handled))return -1;
    for(size_t i=0;i<r;++i)if(permit(fd,read[i],read_access,handled))return -1;
    if(syscall(SYS_landlock_restrict_self,fd,0))return -1;
    close(fd);
    const sock_filter* filter=network?guarded:alone;
    sock_fprog program{static_cast<unsigned short>(network?sizeof(guarded)/sizeof(*guarded):sizeof(alone)/sizeof(*alone)),const_cast<sock_filter*>(filter)};
    return prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&program,0,0);
}
