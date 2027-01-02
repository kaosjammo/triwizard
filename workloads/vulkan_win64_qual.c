#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Minimal Vulkan 1.0 ABI declarations so the workload compiles cleanly for both
// Win64 x86-64 and Win64 ARM64 with LLVM-MinGW and no external Vulkan SDK.
typedef uint32_t VkFlags;
typedef uint32_t VkBool32;
typedef uint64_t VkDeviceSize;
typedef int32_t  VkResult;
typedef void    *VkInstance;
typedef void    *VkPhysicalDevice;
typedef void    *VkDevice;
typedef void    *VkQueue;
typedef void    *VkCommandBuffer;
typedef uint64_t VkDeviceMemory;
typedef uint64_t VkBuffer;
typedef uint64_t VkShaderModule;
typedef uint64_t VkDescriptorSetLayout;
typedef uint64_t VkPipelineLayout;
typedef uint64_t VkPipeline;
typedef uint64_t VkPipelineCache;
typedef uint64_t VkDescriptorPool;
typedef uint64_t VkDescriptorSet;
typedef uint64_t VkCommandPool;
typedef uint64_t VkFence;
typedef uint64_t VkSemaphore;
typedef uint64_t VkBufferView;
typedef uint64_t VkSampler;
typedef uint64_t VkImageView;

#define VK_SUCCESS 0
#define VK_NULL_HANDLE 0
#define VK_STRUCTURE_TYPE_APPLICATION_INFO 0
#define VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO 1
#define VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO 2
#define VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO 3
#define VK_STRUCTURE_TYPE_SUBMIT_INFO 4
#define VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO 5
#define VK_STRUCTURE_TYPE_FENCE_CREATE_INFO 8
#define VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO 12
#define VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO 16
#define VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO 18
#define VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO 29
#define VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO 30
#define VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO 32
#define VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO 33
#define VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO 34
#define VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET 35
#define VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO 39
#define VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO 40
#define VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO 42
#define VK_STRUCTURE_TYPE_MEMORY_BARRIER 46

#define VK_QUEUE_COMPUTE_BIT 0x00000002u
#define VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT 0x00000002u
#define VK_MEMORY_PROPERTY_HOST_COHERENT_BIT 0x00000004u
#define VK_BUFFER_USAGE_STORAGE_BUFFER_BIT 0x00000020u
#define VK_SHARING_MODE_EXCLUSIVE 0
#define VK_DESCRIPTOR_TYPE_STORAGE_BUFFER 7
#define VK_SHADER_STAGE_COMPUTE_BIT 0x00000020u
#define VK_PIPELINE_BIND_POINT_COMPUTE 1
#define VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT 0x00000800u
#define VK_ACCESS_SHADER_READ_BIT 0x00000020u
#define VK_ACCESS_SHADER_WRITE_BIT 0x00000040u
#define VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT 0x00000002u
#define VK_COMMAND_BUFFER_LEVEL_PRIMARY 0
#define VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT 0x00000001u
#define VK_WHOLE_SIZE (~0ULL)

typedef struct {
    uint32_t sType;
    const void *pNext;
    const char *pApplicationName;
    uint32_t applicationVersion;
    const char *pEngineName;
    uint32_t engineVersion;
    uint32_t apiVersion;
} VkApplicationInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    const VkApplicationInfo *pApplicationInfo;
    uint32_t enabledLayerCount;
    const char *const *ppEnabledLayerNames;
    uint32_t enabledExtensionCount;
    const char *const *ppEnabledExtensionNames;
} VkInstanceCreateInfo;

typedef struct {
    char extensionName[256];
    uint32_t specVersion;
} VkExtensionProperties;

typedef struct {
    uint32_t apiVersion;
    uint32_t driverVersion;
    uint32_t vendorID;
    uint32_t deviceID;
    uint32_t deviceType;
    char deviceName[256];
    uint8_t pipelineCacheUUID[16];
    // VkPhysicalDeviceLimits is 8-byte aligned (starts at offset 296) and 504 bytes long.
    uint64_t limits[63];
    uint32_t sparseProperties[5];
} VkPhysicalDeviceProperties;
_Static_assert(sizeof(VkPhysicalDeviceProperties) == 824, "VkPhysicalDeviceProperties ABI size");

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags srcAccessMask;
    VkFlags dstAccessMask;
} VkMemoryBarrier;

typedef struct {
    VkFlags linearTilingFeatures;
    VkFlags optimalTilingFeatures;
    VkFlags bufferFeatures;
} VkFormatProperties;

typedef struct {
    VkFlags queueFlags;
    uint32_t queueCount;
    uint32_t timestampValidBits;
    uint32_t minImageTransferGranularity[3];
} VkQueueFamilyProperties;

typedef struct {
    VkFlags propertyFlags;
    uint32_t heapIndex;
} VkMemoryType;

typedef struct {
    VkDeviceSize size;
    VkFlags flags;
} VkMemoryHeap;

typedef struct {
    uint32_t memoryTypeCount;
    VkMemoryType memoryTypes[32];
    uint32_t memoryHeapCount;
    VkMemoryHeap memoryHeaps[16];
} VkPhysicalDeviceMemoryProperties;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t queueFamilyIndex;
    uint32_t queueCount;
    const float *pQueuePriorities;
} VkDeviceQueueCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t queueCreateInfoCount;
    const VkDeviceQueueCreateInfo *pQueueCreateInfos;
    uint32_t enabledLayerCount;
    const char *const *ppEnabledLayerNames;
    uint32_t enabledExtensionCount;
    const char *const *ppEnabledExtensionNames;
    const void *pEnabledFeatures;
} VkDeviceCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    VkDeviceSize size;
    VkFlags usage;
    uint32_t sharingMode;
    uint32_t queueFamilyIndexCount;
    const uint32_t *pQueueFamilyIndices;
} VkBufferCreateInfo;

typedef struct {
    VkDeviceSize size;
    VkDeviceSize alignment;
    uint32_t memoryTypeBits;
} VkMemoryRequirements;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkDeviceSize allocationSize;
    uint32_t memoryTypeIndex;
} VkMemoryAllocateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    size_t codeSize;
    const uint32_t *pCode;
} VkShaderModuleCreateInfo;

typedef struct {
    uint32_t binding;
    uint32_t descriptorType;
    uint32_t descriptorCount;
    VkFlags stageFlags;
    const VkSampler *pImmutableSamplers;
} VkDescriptorSetLayoutBinding;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t bindingCount;
    const VkDescriptorSetLayoutBinding *pBindings;
} VkDescriptorSetLayoutCreateInfo;

typedef struct {
    VkFlags stageFlags;
    uint32_t offset;
    uint32_t size;
} VkPushConstantRange;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t setLayoutCount;
    const VkDescriptorSetLayout *pSetLayouts;
    uint32_t pushConstantRangeCount;
    const VkPushConstantRange *pPushConstantRanges;
} VkPipelineLayoutCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    VkFlags stage;
    VkShaderModule module;
    const char *pName;
    const void *pSpecializationInfo;
} VkPipelineShaderStageCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    VkPipelineShaderStageCreateInfo stage;
    VkPipelineLayout layout;
    VkPipeline basePipelineHandle;
    int32_t basePipelineIndex;
} VkComputePipelineCreateInfo;

typedef struct {
    uint32_t type;
    uint32_t descriptorCount;
} VkDescriptorPoolSize;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t maxSets;
    uint32_t poolSizeCount;
    const VkDescriptorPoolSize *pPoolSizes;
} VkDescriptorPoolCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkDescriptorPool descriptorPool;
    uint32_t descriptorSetCount;
    const VkDescriptorSetLayout *pSetLayouts;
} VkDescriptorSetAllocateInfo;

typedef struct {
    VkBuffer buffer;
    VkDeviceSize offset;
    VkDeviceSize range;
} VkDescriptorBufferInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkDescriptorSet dstSet;
    uint32_t dstBinding;
    uint32_t dstArrayElement;
    uint32_t descriptorCount;
    uint32_t descriptorType;
    const void *pImageInfo;
    const VkDescriptorBufferInfo *pBufferInfo;
    const VkBufferView *pTexelBufferView;
} VkWriteDescriptorSet;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t queueFamilyIndex;
} VkCommandPoolCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkCommandPool commandPool;
    uint32_t level;
    uint32_t commandBufferCount;
} VkCommandBufferAllocateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
    const void *pInheritanceInfo;
} VkCommandBufferBeginInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    VkFlags flags;
} VkFenceCreateInfo;

typedef struct {
    uint32_t sType;
    const void *pNext;
    uint32_t waitSemaphoreCount;
    const VkSemaphore *pWaitSemaphores;
    const VkFlags *pWaitDstStageMask;
    uint32_t commandBufferCount;
    const VkCommandBuffer *pCommandBuffers;
    uint32_t signalSemaphoreCount;
    const VkSemaphore *pSignalSemaphores;
} VkSubmitInfo;

typedef void *(WINAPI *PFN_vkGetInstanceProcAddr)(VkInstance, const char *);
typedef VkResult (WINAPI *PFN_vkEnumerateInstanceExtensionProperties)(const char *, uint32_t *, VkExtensionProperties *);
typedef VkResult (WINAPI *PFN_vkCreateInstance)(const VkInstanceCreateInfo *, const void *, VkInstance *);
typedef void (WINAPI *PFN_vkDestroyInstance)(VkInstance, const void *);
typedef VkResult (WINAPI *PFN_vkEnumeratePhysicalDevices)(VkInstance, uint32_t *, VkPhysicalDevice *);
typedef void (WINAPI *PFN_vkGetPhysicalDeviceProperties)(VkPhysicalDevice, VkPhysicalDeviceProperties *);
typedef void (WINAPI *PFN_vkGetPhysicalDeviceFormatProperties)(VkPhysicalDevice, uint32_t, VkFormatProperties *);
typedef void (WINAPI *PFN_vkGetPhysicalDeviceQueueFamilyProperties)(VkPhysicalDevice, uint32_t *, VkQueueFamilyProperties *);
typedef void (WINAPI *PFN_vkGetPhysicalDeviceMemoryProperties)(VkPhysicalDevice, VkPhysicalDeviceMemoryProperties *);
typedef VkResult (WINAPI *PFN_vkCreateDevice)(VkPhysicalDevice, const VkDeviceCreateInfo *, const void *, VkDevice *);
typedef void (WINAPI *PFN_vkDestroyDevice)(VkDevice, const void *);
typedef void (WINAPI *PFN_vkGetDeviceQueue)(VkDevice, uint32_t, uint32_t, VkQueue *);
typedef VkResult (WINAPI *PFN_vkCreateBuffer)(VkDevice, const VkBufferCreateInfo *, const void *, VkBuffer *);
typedef void (WINAPI *PFN_vkDestroyBuffer)(VkDevice, VkBuffer, const void *);
typedef void (WINAPI *PFN_vkGetBufferMemoryRequirements)(VkDevice, VkBuffer, VkMemoryRequirements *);
typedef VkResult (WINAPI *PFN_vkAllocateMemory)(VkDevice, const VkMemoryAllocateInfo *, const void *, VkDeviceMemory *);
typedef void (WINAPI *PFN_vkFreeMemory)(VkDevice, VkDeviceMemory, const void *);
typedef VkResult (WINAPI *PFN_vkBindBufferMemory)(VkDevice, VkBuffer, VkDeviceMemory, VkDeviceSize);
typedef VkResult (WINAPI *PFN_vkMapMemory)(VkDevice, VkDeviceMemory, VkDeviceSize, VkDeviceSize, VkFlags, void **);
typedef void (WINAPI *PFN_vkUnmapMemory)(VkDevice, VkDeviceMemory);
typedef VkResult (WINAPI *PFN_vkCreateShaderModule)(VkDevice, const VkShaderModuleCreateInfo *, const void *, VkShaderModule *);
typedef void (WINAPI *PFN_vkDestroyShaderModule)(VkDevice, VkShaderModule, const void *);
typedef VkResult (WINAPI *PFN_vkCreateDescriptorSetLayout)(VkDevice, const VkDescriptorSetLayoutCreateInfo *, const void *, VkDescriptorSetLayout *);
typedef void (WINAPI *PFN_vkDestroyDescriptorSetLayout)(VkDevice, VkDescriptorSetLayout, const void *);
typedef VkResult (WINAPI *PFN_vkCreatePipelineLayout)(VkDevice, const VkPipelineLayoutCreateInfo *, const void *, VkPipelineLayout *);
typedef void (WINAPI *PFN_vkDestroyPipelineLayout)(VkDevice, VkPipelineLayout, const void *);
typedef VkResult (WINAPI *PFN_vkCreateComputePipelines)(VkDevice, VkPipelineCache, uint32_t, const VkComputePipelineCreateInfo *, const void *, VkPipeline *);
typedef void (WINAPI *PFN_vkDestroyPipeline)(VkDevice, VkPipeline, const void *);
typedef VkResult (WINAPI *PFN_vkCreateDescriptorPool)(VkDevice, const VkDescriptorPoolCreateInfo *, const void *, VkDescriptorPool *);
typedef void (WINAPI *PFN_vkDestroyDescriptorPool)(VkDevice, VkDescriptorPool, const void *);
typedef VkResult (WINAPI *PFN_vkAllocateDescriptorSets)(VkDevice, const VkDescriptorSetAllocateInfo *, VkDescriptorSet *);
typedef void (WINAPI *PFN_vkUpdateDescriptorSets)(VkDevice, uint32_t, const VkWriteDescriptorSet *, uint32_t, const void *);
typedef VkResult (WINAPI *PFN_vkCreateCommandPool)(VkDevice, const VkCommandPoolCreateInfo *, const void *, VkCommandPool *);
typedef void (WINAPI *PFN_vkDestroyCommandPool)(VkDevice, VkCommandPool, const void *);
typedef VkResult (WINAPI *PFN_vkAllocateCommandBuffers)(VkDevice, const VkCommandBufferAllocateInfo *, VkCommandBuffer *);
typedef VkResult (WINAPI *PFN_vkResetCommandBuffer)(VkCommandBuffer, VkFlags);
typedef VkResult (WINAPI *PFN_vkBeginCommandBuffer)(VkCommandBuffer, const VkCommandBufferBeginInfo *);
typedef VkResult (WINAPI *PFN_vkEndCommandBuffer)(VkCommandBuffer);
typedef void (WINAPI *PFN_vkCmdBindPipeline)(VkCommandBuffer, uint32_t, VkPipeline);
typedef void (WINAPI *PFN_vkCmdBindDescriptorSets)(VkCommandBuffer, uint32_t, VkPipelineLayout, uint32_t, uint32_t, const VkDescriptorSet *, uint32_t, const uint32_t *);
typedef void (WINAPI *PFN_vkCmdPushConstants)(VkCommandBuffer, VkPipelineLayout, VkFlags, uint32_t, uint32_t, const void *);
typedef void (WINAPI *PFN_vkCmdDispatch)(VkCommandBuffer, uint32_t, uint32_t, uint32_t);
typedef void (WINAPI *PFN_vkCmdPipelineBarrier)(
    VkCommandBuffer, VkFlags, VkFlags, VkFlags,
    uint32_t, const VkMemoryBarrier *, uint32_t, const void *, uint32_t, const void *);
typedef VkResult (WINAPI *PFN_vkCreateFence)(VkDevice, const VkFenceCreateInfo *, const void *, VkFence *);
typedef void (WINAPI *PFN_vkDestroyFence)(VkDevice, VkFence, const void *);
typedef VkResult (WINAPI *PFN_vkResetFences)(VkDevice, uint32_t, const VkFence *);
typedef VkResult (WINAPI *PFN_vkWaitForFences)(VkDevice, uint32_t, const VkFence *, VkBool32, uint64_t);
typedef VkResult (WINAPI *PFN_vkQueueSubmit)(VkQueue, uint32_t, const VkSubmitInfo *, VkFence);

// Validated SPIR-V 1.0 compute shader (spirv-val --target-env vulkan1.0 PASS):
// For each idx < pc.count: mixes data[idx] with pc.seed over 16 rounds of Murmur3-like avalanching.
static const uint32_t QUAL_COMPUTE_SPV[] = {
    0x07230203u, 0x00010000u, 0x0008000bu, 0x00000059u, 0x00000000u, 0x00020011u, 0x00000001u, 0x0006000bu,
    0x00000001u, 0x4c534c47u, 0x6474732eu, 0x3035342eu, 0x00000000u, 0x0003000eu, 0x00000000u, 0x00000001u,
    0x0006000fu, 0x00000005u, 0x00000004u, 0x6e69616du, 0x00000000u, 0x0000000bu, 0x00060010u, 0x00000004u,
    0x00000011u, 0x00000040u, 0x00000001u, 0x00000001u, 0x00030003u, 0x00000002u, 0x000001c2u, 0x00040005u,
    0x00000004u, 0x6e69616du, 0x00000000u, 0x00030005u, 0x00000008u, 0x00786469u, 0x00080005u, 0x0000000bu,
    0x475f6c67u, 0x61626f6cu, 0x766e496cu, 0x7461636fu, 0x496e6f69u, 0x00000044u, 0x00030005u, 0x00000011u,
    0x00004350u, 0x00050006u, 0x00000011u, 0x00000000u, 0x64656573u, 0x00000000u, 0x00050006u, 0x00000011u,
    0x00000001u, 0x6e756f63u, 0x00000074u, 0x00030005u, 0x00000013u, 0x00006370u, 0x00030005u, 0x0000001eu,
    0x00000078u, 0x00030005u, 0x00000020u, 0x00667542u, 0x00050006u, 0x00000020u, 0x00000000u, 0x61746164u,
    0x00000000u, 0x00030005u, 0x00000022u, 0x00000000u, 0x00030005u, 0x0000002fu, 0x00000069u, 0x00040047u,
    0x0000000bu, 0x0000000bu, 0x0000001cu, 0x00030047u, 0x00000011u, 0x00000002u, 0x00050048u, 0x00000011u,
    0x00000000u, 0x00000023u, 0x00000000u, 0x00050048u, 0x00000011u, 0x00000001u, 0x00000023u, 0x00000004u,
    0x00040047u, 0x0000001fu, 0x00000006u, 0x00000004u, 0x00030047u, 0x00000020u, 0x00000003u, 0x00050048u,
    0x00000020u, 0x00000000u, 0x00000023u, 0x00000000u, 0x00040047u, 0x00000022u, 0x00000021u, 0x00000000u,
    0x00040047u, 0x00000022u, 0x00000022u, 0x00000000u, 0x00040047u, 0x00000058u, 0x0000000bu, 0x00000019u,
    0x00020013u, 0x00000002u, 0x00030021u, 0x00000003u, 0x00000002u, 0x00040015u, 0x00000006u, 0x00000020u,
    0x00000000u, 0x00040020u, 0x00000007u, 0x00000007u, 0x00000006u, 0x00040017u, 0x00000009u, 0x00000006u,
    0x00000003u, 0x00040020u, 0x0000000au, 0x00000001u, 0x00000009u, 0x0004003bu, 0x0000000au, 0x0000000bu,
    0x00000001u, 0x0004002bu, 0x00000006u, 0x0000000cu, 0x00000000u, 0x00040020u, 0x0000000du, 0x00000001u,
    0x00000006u, 0x0004001eu, 0x00000011u, 0x00000006u, 0x00000006u, 0x00040020u, 0x00000012u, 0x00000009u,
    0x00000011u, 0x0004003bu, 0x00000012u, 0x00000013u, 0x00000009u, 0x00040015u, 0x00000014u, 0x00000020u,
    0x00000001u, 0x0004002bu, 0x00000014u, 0x00000015u, 0x00000001u, 0x00040020u, 0x00000016u, 0x00000009u,
    0x00000006u, 0x00020014u, 0x00000019u, 0x0003001du, 0x0000001fu, 0x00000006u, 0x0003001eu, 0x00000020u,
    0x0000001fu, 0x00040020u, 0x00000021u, 0x00000002u, 0x00000020u, 0x0004003bu, 0x00000021u, 0x00000022u,
    0x00000002u, 0x0004002bu, 0x00000014u, 0x00000023u, 0x00000000u, 0x00040020u, 0x00000025u, 0x00000002u,
    0x00000006u, 0x0004002bu, 0x00000006u, 0x0000002cu, 0x9e3779b1u, 0x0004002bu, 0x00000006u, 0x00000036u,
    0x00000010u, 0x0004002bu, 0x00000006u, 0x0000003cu, 0x7feb352du, 0x0004002bu, 0x00000006u, 0x00000040u,
    0x0000000fu, 0x0004002bu, 0x00000006u, 0x00000044u, 0x846ca68bu, 0x0004002bu, 0x00000006u, 0x00000056u,
    0x00000040u, 0x0004002bu, 0x00000006u, 0x00000057u, 0x00000001u, 0x0006002cu, 0x00000009u, 0x00000058u,
    0x00000056u, 0x00000057u, 0x00000057u, 0x00050036u, 0x00000002u, 0x00000004u, 0x00000000u, 0x00000003u,
    0x000200f8u, 0x00000005u, 0x0004003bu, 0x00000007u, 0x00000008u, 0x00000007u, 0x0004003bu, 0x00000007u,
    0x0000001eu, 0x00000007u, 0x0004003bu, 0x00000007u, 0x0000002fu, 0x00000007u, 0x00050041u, 0x0000000du,
    0x0000000eu, 0x0000000bu, 0x0000000cu, 0x0004003du, 0x00000006u, 0x0000000fu, 0x0000000eu, 0x0003003eu,
    0x00000008u, 0x0000000fu, 0x0004003du, 0x00000006u, 0x00000010u, 0x00000008u, 0x00050041u, 0x00000016u,
    0x00000017u, 0x00000013u, 0x00000015u, 0x0004003du, 0x00000006u, 0x00000018u, 0x00000017u, 0x000500aeu,
    0x00000019u, 0x0000001au, 0x00000010u, 0x00000018u, 0x000300f7u, 0x0000001cu, 0x00000000u, 0x000400fau,
    0x0000001au, 0x0000001bu, 0x0000001cu, 0x000200f8u, 0x0000001bu, 0x000100fdu, 0x000200f8u, 0x0000001cu,
    0x0004003du, 0x00000006u, 0x00000024u, 0x00000008u, 0x00060041u, 0x00000025u, 0x00000026u, 0x00000022u,
    0x00000023u, 0x00000024u, 0x0004003du, 0x00000006u, 0x00000027u, 0x00000026u, 0x00050041u, 0x00000016u,
    0x00000028u, 0x00000013u, 0x00000023u, 0x0004003du, 0x00000006u, 0x00000029u, 0x00000028u, 0x000500c6u,
    0x00000006u, 0x0000002au, 0x00000027u, 0x00000029u, 0x0004003du, 0x00000006u, 0x0000002bu, 0x00000008u,
    0x00050084u, 0x00000006u, 0x0000002du, 0x0000002bu, 0x0000002cu, 0x000500c6u, 0x00000006u, 0x0000002eu,
    0x0000002au, 0x0000002du, 0x0003003eu, 0x0000001eu, 0x0000002eu, 0x0003003eu, 0x0000002fu, 0x0000000cu,
    0x000200f9u, 0x00000030u, 0x000200f8u, 0x00000030u, 0x000400f6u, 0x00000032u, 0x00000033u, 0x00000000u,
    0x000200f9u, 0x00000034u, 0x000200f8u, 0x00000034u, 0x0004003du, 0x00000006u, 0x00000035u, 0x0000002fu,
    0x000500b0u, 0x00000019u, 0x00000037u, 0x00000035u, 0x00000036u, 0x000400fau, 0x00000037u, 0x00000031u,
    0x00000032u, 0x000200f8u, 0x00000031u, 0x0004003du, 0x00000006u, 0x00000038u, 0x0000001eu, 0x000500c2u,
    0x00000006u, 0x00000039u, 0x00000038u, 0x00000036u, 0x0004003du, 0x00000006u, 0x0000003au, 0x0000001eu,
    0x000500c6u, 0x00000006u, 0x0000003bu, 0x0000003au, 0x00000039u, 0x0003003eu, 0x0000001eu, 0x0000003bu,
    0x0004003du, 0x00000006u, 0x0000003du, 0x0000001eu, 0x00050084u, 0x00000006u, 0x0000003eu, 0x0000003du,
    0x0000003cu, 0x0003003eu, 0x0000001eu, 0x0000003eu, 0x0004003du, 0x00000006u, 0x0000003fu, 0x0000001eu,
    0x000500c2u, 0x00000006u, 0x00000041u, 0x0000003fu, 0x00000040u, 0x0004003du, 0x00000006u, 0x00000042u,
    0x0000001eu, 0x000500c6u, 0x00000006u, 0x00000043u, 0x00000042u, 0x00000041u, 0x0003003eu, 0x0000001eu,
    0x00000043u, 0x0004003du, 0x00000006u, 0x00000045u, 0x0000001eu, 0x00050084u, 0x00000006u, 0x00000046u,
    0x00000045u, 0x00000044u, 0x0003003eu, 0x0000001eu, 0x00000046u, 0x0004003du, 0x00000006u, 0x00000047u,
    0x0000001eu, 0x000500c2u, 0x00000006u, 0x00000048u, 0x00000047u, 0x00000036u, 0x0004003du, 0x00000006u,
    0x00000049u, 0x0000001eu, 0x000500c6u, 0x00000006u, 0x0000004au, 0x00000049u, 0x00000048u, 0x0003003eu,
    0x0000001eu, 0x0000004au, 0x00050041u, 0x00000016u, 0x0000004bu, 0x00000013u, 0x00000023u, 0x0004003du,
    0x00000006u, 0x0000004cu, 0x0000004bu, 0x0004003du, 0x00000006u, 0x0000004du, 0x0000002fu, 0x00050080u,
    0x00000006u, 0x0000004eu, 0x0000004cu, 0x0000004du, 0x0004003du, 0x00000006u, 0x0000004fu, 0x0000001eu,
    0x00050080u, 0x00000006u, 0x00000050u, 0x0000004fu, 0x0000004eu, 0x0003003eu, 0x0000001eu, 0x00000050u,
    0x000200f9u, 0x00000033u, 0x000200f8u, 0x00000033u, 0x0004003du, 0x00000006u, 0x00000051u, 0x0000002fu,
    0x00050080u, 0x00000006u, 0x00000052u, 0x00000051u, 0x00000015u, 0x0003003eu, 0x0000002fu, 0x00000052u,
    0x000200f9u, 0x00000030u, 0x000200f8u, 0x00000032u, 0x0004003du, 0x00000006u, 0x00000053u, 0x00000008u,
    0x0004003du, 0x00000006u, 0x00000054u, 0x0000001eu, 0x00060041u, 0x00000025u, 0x00000055u, 0x00000022u,
    0x00000023u, 0x00000053u, 0x0003003eu, 0x00000055u, 0x00000054u, 0x000100fdu, 0x00010038u,
};

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30;
    x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27;
    x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static uint32_t cpu_step(uint32_t x, uint32_t seed, uint32_t idx) {
    x ^= seed ^ (idx * 2654435761u);
    for (uint32_t i = 0; i < 16u; i++) {
        x ^= x >> 16u;
        x *= 0x7feb352du;
        x ^= x >> 15u;
        x *= 0x846ca68bu;
        x ^= x >> 16u;
        x += seed + i;
    }
    return x;
}

static int cmp_double(const void *a, const void *b) {
    double da = *(const double *)a;
    double db = *(const double *)b;
    return (da > db) - (da < db);
}

static double percentile(double *sorted, int n, double p) {
    if (n <= 0) return 0.0;
    double idx = (p / 100.0) * (double)(n - 1);
    int lo = (int)idx;
    int hi = lo + 1 < n ? lo + 1 : lo;
    double frac = idx - (double)lo;
    return sorted[lo] * (1.0 - frac) + sorted[hi] * frac;
}

int main(int argc, char **argv) {
    int frames = 60;
    int dispatches_per_frame = 32;
    int thunk_iters = 10000;
    uint32_t elem_count = 4096;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--frames") == 0 && i + 1 < argc) {
            frames = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--dispatches") == 0 && i + 1 < argc) {
            dispatches_per_frame = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--thunk-iters") == 0 && i + 1 < argc) {
            thunk_iters = atoi(argv[++i]);
        }
    }
    if (frames < 2) frames = 2;
    if (dispatches_per_frame < 1) dispatches_per_frame = 1;

    LARGE_INTEGER freq;
    QueryPerformanceFrequency(&freq);

    HMODULE hVk = LoadLibraryA("vulkan-1.dll");
    if (!hVk) {
        printf("VK_LOADER status=MISSING_DLL err=%lu\n", (unsigned long)GetLastError());
        fflush(stdout);
        return 0;
    }

    PFN_vkGetInstanceProcAddr pGetProc = (PFN_vkGetInstanceProcAddr)GetProcAddress(hVk, "vkGetInstanceProcAddr");
    PFN_vkEnumerateInstanceExtensionProperties pEnumExt =
        pGetProc ? (PFN_vkEnumerateInstanceExtensionProperties)pGetProc(NULL, "vkEnumerateInstanceExtensionProperties") : NULL;
    PFN_vkCreateInstance pCreateInst =
        pGetProc ? (PFN_vkCreateInstance)pGetProc(NULL, "vkCreateInstance") : NULL;

    uint32_t ext_count = 0;
    VkResult ext_res = pEnumExt ? pEnumExt(NULL, &ext_count, NULL) : -1;
    printf("VK_LOADER status=LOADED getproc=%d ext_res=%d ext_count=%u\n",
           pGetProc != NULL, (int)ext_res, ext_count);

    if (!pCreateInst) {
        printf("VK_DEVICE status=NO_CREATE_INSTANCE\n");
        fflush(stdout);
        return 0;
    }

    VkApplicationInfo app_info;
    memset(&app_info, 0, sizeof(app_info));
    app_info.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO;
    app_info.pApplicationName = "hex-vulkan-qual";
    app_info.applicationVersion = 1;
    app_info.apiVersion = (1u << 22); // VK_API_VERSION_1_0

    VkInstanceCreateInfo inst_ci;
    memset(&inst_ci, 0, sizeof(inst_ci));
    inst_ci.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
    inst_ci.pApplicationInfo = &app_info;

    VkInstance inst = NULL;
    VkResult res = pCreateInst(&inst_ci, NULL, &inst);
    if (res != VK_SUCCESS || !inst) {
        printf("VK_DEVICE status=NO_ICD create_instance_res=%d\n", (int)res);
        fflush(stdout);
        return 0;
    }

#define LOAD_VK(name) PFN_##name p_##name = (PFN_##name)pGetProc(inst, #name)
    LOAD_VK(vkDestroyInstance);
    LOAD_VK(vkEnumeratePhysicalDevices);
    LOAD_VK(vkGetPhysicalDeviceProperties);
    LOAD_VK(vkGetPhysicalDeviceFormatProperties);
    LOAD_VK(vkGetPhysicalDeviceQueueFamilyProperties);
    LOAD_VK(vkGetPhysicalDeviceMemoryProperties);
    LOAD_VK(vkCreateDevice);
    LOAD_VK(vkDestroyDevice);
    LOAD_VK(vkGetDeviceQueue);
    LOAD_VK(vkCreateBuffer);
    LOAD_VK(vkDestroyBuffer);
    LOAD_VK(vkGetBufferMemoryRequirements);
    LOAD_VK(vkAllocateMemory);
    LOAD_VK(vkFreeMemory);
    LOAD_VK(vkBindBufferMemory);
    LOAD_VK(vkMapMemory);
    LOAD_VK(vkUnmapMemory);
    LOAD_VK(vkCreateShaderModule);
    LOAD_VK(vkDestroyShaderModule);
    LOAD_VK(vkCreateDescriptorSetLayout);
    LOAD_VK(vkDestroyDescriptorSetLayout);
    LOAD_VK(vkCreatePipelineLayout);
    LOAD_VK(vkDestroyPipelineLayout);
    LOAD_VK(vkCreateComputePipelines);
    LOAD_VK(vkDestroyPipeline);
    LOAD_VK(vkCreateDescriptorPool);
    LOAD_VK(vkDestroyDescriptorPool);
    LOAD_VK(vkAllocateDescriptorSets);
    LOAD_VK(vkUpdateDescriptorSets);
    LOAD_VK(vkCreateCommandPool);
    LOAD_VK(vkDestroyCommandPool);
    LOAD_VK(vkAllocateCommandBuffers);
    LOAD_VK(vkResetCommandBuffer);
    LOAD_VK(vkBeginCommandBuffer);
    LOAD_VK(vkEndCommandBuffer);
    LOAD_VK(vkCmdBindPipeline);
    LOAD_VK(vkCmdBindDescriptorSets);
    LOAD_VK(vkCmdPushConstants);
    LOAD_VK(vkCmdDispatch);
    LOAD_VK(vkCmdPipelineBarrier);
    LOAD_VK(vkCreateFence);
    LOAD_VK(vkDestroyFence);
    LOAD_VK(vkResetFences);
    LOAD_VK(vkWaitForFences);
    LOAD_VK(vkQueueSubmit);
#undef LOAD_VK

    uint32_t pd_count = 0;
    res = p_vkEnumeratePhysicalDevices(inst, &pd_count, NULL);
    if (res != VK_SUCCESS || pd_count == 0) {
        printf("VK_DEVICE status=NO_PHYSICAL_DEVICE res=%d count=%u\n", (int)res, pd_count);
        if (p_vkDestroyInstance) p_vkDestroyInstance(inst, NULL);
        fflush(stdout);
        return 0;
    }

    VkPhysicalDevice pdevs[8];
    if (pd_count > 8) pd_count = 8;
    p_vkEnumeratePhysicalDevices(inst, &pd_count, pdevs);
    VkPhysicalDevice pdev = pdevs[0];

    VkPhysicalDeviceProperties props;
    memset(&props, 0, sizeof(props));
    p_vkGetPhysicalDeviceProperties(pdev, &props);
    printf("VK_DEVICE status=READY count=%u vendor=0x%04x device=0x%04x api=%u.%u.%u name=\"%s\"\n",
           pd_count, props.vendorID, props.deviceID,
           (props.apiVersion >> 22) & 0x7fu,
           (props.apiVersion >> 12) & 0x3ffu,
           props.apiVersion & 0xfffu,
           props.deviceName);

    // Phase 1: ARM64EC -> winevulkan.so thunk crossing rate micro-stress
    LARGE_INTEGER tt0, tt1;
    uint64_t fmt_acc = 0;
    QueryPerformanceCounter(&tt0);
    for (int i = 0; i < thunk_iters; i++) {
        VkFormatProperties fp;
        p_vkGetPhysicalDeviceFormatProperties(pdev, (uint32_t)(37 + (i & 7)), &fp);
        fmt_acc ^= (uint64_t)fp.optimalTilingFeatures + (uint64_t)fp.bufferFeatures;
    }
    QueryPerformanceCounter(&tt1);
    double thunk_ms = (double)(tt1.QuadPart - tt0.QuadPart) * 1000.0 / (double)freq.QuadPart;
    double kcalls_s = thunk_ms > 0.0 ? ((double)thunk_iters / thunk_ms) : 0.0;
    printf("VK_THUNK status=PASS calls=%d ms=%.3f kcalls_per_s=%.1f acc=%016llx\n",
           thunk_iters, thunk_ms, kcalls_s, (unsigned long long)fmt_acc);

    // Phase 2: Find compute queue family + host-visible memory type
    uint32_t qf_count = 0;
    p_vkGetPhysicalDeviceQueueFamilyProperties(pdev, &qf_count, NULL);
    VkQueueFamilyProperties qfs[16];
    if (qf_count > 16) qf_count = 16;
    p_vkGetPhysicalDeviceQueueFamilyProperties(pdev, &qf_count, qfs);
    uint32_t comp_qf = UINT32_MAX;
    for (uint32_t i = 0; i < qf_count; i++) {
        if (qfs[i].queueFlags & VK_QUEUE_COMPUTE_BIT) {
            comp_qf = i;
            break;
        }
    }
    if (comp_qf == UINT32_MAX) {
        printf("VK_COMPUTE status=NO_COMPUTE_QUEUE\n");
        p_vkDestroyInstance(inst, NULL);
        fflush(stdout);
        return 0;
    }

    float q_prio = 1.0f;
    VkDeviceQueueCreateInfo qci;
    memset(&qci, 0, sizeof(qci));
    qci.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO;
    qci.queueFamilyIndex = comp_qf;
    qci.queueCount = 1;
    qci.pQueuePriorities = &q_prio;

    VkDeviceCreateInfo dci;
    memset(&dci, 0, sizeof(dci));
    dci.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO;
    dci.queueCreateInfoCount = 1;
    dci.pQueueCreateInfos = &qci;

    VkDevice dev = NULL;
    res = p_vkCreateDevice(pdev, &dci, NULL, &dev);
    if (res != VK_SUCCESS || !dev) {
        printf("VK_COMPUTE status=CREATE_DEVICE_FAIL res=%d\n", (int)res);
        p_vkDestroyInstance(inst, NULL);
        fflush(stdout);
        return 2;
    }

    VkQueue queue = NULL;
    p_vkGetDeviceQueue(dev, comp_qf, 0, &queue);

    VkDeviceSize buf_bytes = (VkDeviceSize)elem_count * sizeof(uint32_t);
    VkBufferCreateInfo bci;
    memset(&bci, 0, sizeof(bci));
    bci.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
    bci.size = buf_bytes;
    bci.usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
    bci.sharingMode = VK_SHARING_MODE_EXCLUSIVE;

    VkBuffer buf = VK_NULL_HANDLE;
    res = p_vkCreateBuffer(dev, &bci, NULL, &buf);
    VkMemoryRequirements req;
    p_vkGetBufferMemoryRequirements(dev, buf, &req);

    VkPhysicalDeviceMemoryProperties mprops;
    p_vkGetPhysicalDeviceMemoryProperties(pdev, &mprops);
    uint32_t mem_idx = UINT32_MAX;
    VkFlags want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    for (uint32_t i = 0; i < mprops.memoryTypeCount; i++) {
        if ((req.memoryTypeBits & (1u << i)) && ((mprops.memoryTypes[i].propertyFlags & want) == want)) {
            mem_idx = i;
            break;
        }
    }
    if (res != VK_SUCCESS || mem_idx == UINT32_MAX) {
        printf("VK_COMPUTE status=MEMORY_FAIL res=%d mem_idx=%u\n", (int)res, mem_idx);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 3;
    }

    VkMemoryAllocateInfo mai = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, NULL, req.size, mem_idx};
    VkDeviceMemory mem = VK_NULL_HANDLE;
    res = p_vkAllocateMemory(dev, &mai, NULL, &mem);
    if (res == VK_SUCCESS) res = p_vkBindBufferMemory(dev, buf, mem, 0);
    if (res != VK_SUCCESS) {
        printf("VK_COMPUTE status=BIND_MEMORY_FAIL res=%d\n", (int)res);
        if (mem) p_vkFreeMemory(dev, mem, NULL);
        p_vkDestroyBuffer(dev, buf, NULL);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 3;
    }

    uint32_t *cpu_ref = (uint32_t *)malloc(sizeof(uint32_t) * elem_count);
    uint32_t *mapped = NULL;
    res = p_vkMapMemory(dev, mem, 0, VK_WHOLE_SIZE, 0, (void **)&mapped);
    if (res != VK_SUCCESS || !mapped || !cpu_ref) {
        printf("VK_COMPUTE status=MAP_INIT_FAIL res=%d\n", (int)res);
        free(cpu_ref);
        p_vkFreeMemory(dev, mem, NULL);
        p_vkDestroyBuffer(dev, buf, NULL);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 3;
    }
    for (uint32_t i = 0; i < elem_count; i++) {
        uint32_t v = (i * 0x9e3779b1u) ^ 0xdeadbeefu;
        mapped[i] = v;
        cpu_ref[i] = v;
    }
    p_vkUnmapMemory(dev, mem);

    VkShaderModuleCreateInfo smci = {
        VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, NULL, 0, sizeof(QUAL_COMPUTE_SPV), QUAL_COMPUTE_SPV
    };
    VkShaderModule sm = VK_NULL_HANDLE;
    res = p_vkCreateShaderModule(dev, &smci, NULL, &sm);

    VkDescriptorSetLayoutBinding dslb = {0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL};
    VkDescriptorSetLayoutCreateInfo dslci = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, NULL, 0, 1, &dslb};
    VkDescriptorSetLayout dsl = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) res = p_vkCreateDescriptorSetLayout(dev, &dslci, NULL, &dsl);

    VkPushConstantRange pcr = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 8};
    VkPipelineLayoutCreateInfo plci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, NULL, 0, 1, &dsl, 1, &pcr};
    VkPipelineLayout pl = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) res = p_vkCreatePipelineLayout(dev, &plci, NULL, &pl);

    LARGE_INTEGER pt0, pt1;
    QueryPerformanceCounter(&pt0);
    VkComputePipelineCreateInfo cpci;
    memset(&cpci, 0, sizeof(cpci));
    cpci.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO;
    cpci.stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    cpci.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
    cpci.stage.module = sm;
    cpci.stage.pName = "main";
    cpci.layout = pl;
    VkPipeline pipe = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) {
        res = p_vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &cpci, NULL, &pipe);
    }
    QueryPerformanceCounter(&pt1);
    double pipe_ms = (double)(pt1.QuadPart - pt0.QuadPart) * 1000.0 / (double)freq.QuadPart;

    if (res != VK_SUCCESS || !pipe) {
        printf("VK_COMPUTE status=PIPELINE_FAIL res=%d\n", (int)res);
        free(cpu_ref);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 4;
    }

    VkDescriptorPoolSize dps = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
    VkDescriptorPoolCreateInfo dpci = {VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, NULL, 0, 1, 1, &dps};
    VkDescriptorPool dpool = VK_NULL_HANDLE;
    res = p_vkCreateDescriptorPool(dev, &dpci, NULL, &dpool);

    VkDescriptorSetAllocateInfo dsai = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, NULL, dpool, 1, &dsl};
    VkDescriptorSet dset = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) res = p_vkAllocateDescriptorSets(dev, &dsai, &dset);

    VkDescriptorBufferInfo dbi = {buf, 0, buf_bytes};
    VkWriteDescriptorSet wds;
    memset(&wds, 0, sizeof(wds));
    wds.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
    wds.dstSet = dset;
    wds.dstBinding = 0;
    wds.descriptorCount = 1;
    wds.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
    wds.pBufferInfo = &dbi;
    if (res == VK_SUCCESS) p_vkUpdateDescriptorSets(dev, 1, &wds, 0, NULL);

    VkCommandPoolCreateInfo cmdpci = {
        VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, NULL, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, comp_qf
    };
    VkCommandPool cpool = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) res = p_vkCreateCommandPool(dev, &cmdpci, NULL, &cpool);

    VkCommandBufferAllocateInfo cbai = {
        VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, NULL, cpool, VK_COMMAND_BUFFER_LEVEL_PRIMARY, 1
    };
    VkCommandBuffer cmd = NULL;
    if (res == VK_SUCCESS) res = p_vkAllocateCommandBuffers(dev, &cbai, &cmd);

    VkFenceCreateInfo fci = {VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, NULL, 0};
    VkFence fence = VK_NULL_HANDLE;
    if (res == VK_SUCCESS) res = p_vkCreateFence(dev, &fci, NULL, &fence);

    if (res != VK_SUCCESS || !cmd || !fence || !p_vkCmdPipelineBarrier) {
        printf("VK_COMPUTE status=CMD_SETUP_FAIL res=%d\n", (int)res);
        free(cpu_ref);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 4;
    }

    VkMemoryBarrier dispatch_barrier;
    memset(&dispatch_barrier, 0, sizeof(dispatch_barrier));
    dispatch_barrier.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER;
    dispatch_barrier.srcAccessMask = VK_ACCESS_SHADER_WRITE_BIT;
    dispatch_barrier.dstAccessMask = VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_SHADER_WRITE_BIT;

    double *frame_ms = (double *)calloc((size_t)frames, sizeof(double));
    uint32_t groups = (elem_count + 63u) / 64u;
    for (int f = 0; f < frames; f++) {
        LARGE_INTEGER ft0, ft1;
        QueryPerformanceCounter(&ft0);
        res = p_vkResetCommandBuffer(cmd, 0);
        VkCommandBufferBeginInfo bi = {
            VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, NULL, VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, NULL
        };
        if (res == VK_SUCCESS) res = p_vkBeginCommandBuffer(cmd, &bi);
        if (res == VK_SUCCESS) {
            p_vkCmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
            p_vkCmdBindDescriptorSets(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &dset, 0, NULL);
            for (int d = 0; d < dispatches_per_frame; d++) {
                uint32_t pc[2] = {(uint32_t)(f * 1009 + d * 37 + 1), elem_count};
                p_vkCmdPushConstants(cmd, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof(pc), pc);
                p_vkCmdDispatch(cmd, groups, 1, 1);
                if (d + 1 < dispatches_per_frame) {
                    p_vkCmdPipelineBarrier(
                        cmd,
                        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                        0, 1, &dispatch_barrier, 0, NULL, 0, NULL);
                }
            }
            res = p_vkEndCommandBuffer(cmd);
        }

        if (res == VK_SUCCESS) res = p_vkResetFences(dev, 1, &fence);
        VkSubmitInfo si;
        memset(&si, 0, sizeof(si));
        si.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
        si.commandBufferCount = 1;
        si.pCommandBuffers = &cmd;
        if (res == VK_SUCCESS) res = p_vkQueueSubmit(queue, 1, &si, fence);
        if (res == VK_SUCCESS) res = p_vkWaitForFences(dev, 1, &fence, 1, 10000000000ULL);
        QueryPerformanceCounter(&ft1);
        if (res != VK_SUCCESS) {
            printf("VK_COMPUTE status=SUBMIT_OR_WAIT_FAIL frame=%d res=%d\n", f, (int)res);
            free(frame_ms);
            free(cpu_ref);
            p_vkDestroyDevice(dev, NULL);
            p_vkDestroyInstance(inst, NULL);
            return 5;
        }
        frame_ms[f] = (double)(ft1.QuadPart - ft0.QuadPart) * 1000.0 / (double)freq.QuadPart;
    }

    // Compute CPU reference outside GPU frame timing so VK_COMPUTE measures GPU + recording only.
    for (int f = 0; f < frames; f++) {
        for (int d = 0; d < dispatches_per_frame; d++) {
            uint32_t seed = (uint32_t)(f * 1009 + d * 37 + 1);
            for (uint32_t idx = 0; idx < elem_count; idx++) {
                cpu_ref[idx] = cpu_step(cpu_ref[idx], seed, idx);
            }
        }
    }

    mapped = NULL;
    res = p_vkMapMemory(dev, mem, 0, VK_WHOLE_SIZE, 0, (void **)&mapped);
    if (res != VK_SUCCESS || !mapped) {
        printf("VK_COMPUTE status=MAP_READBACK_FAIL res=%d\n", (int)res);
        free(frame_ms);
        free(cpu_ref);
        p_vkDestroyDevice(dev, NULL);
        p_vkDestroyInstance(inst, NULL);
        return 5;
    }
    uint64_t gpu_crc = 0x1122334455667788ULL;
    uint64_t ref_crc = 0x1122334455667788ULL;
    uint32_t mismatches = 0;
    for (uint32_t i = 0; i < elem_count; i++) {
        gpu_crc = mix64(gpu_crc ^ mapped[i]);
        ref_crc = mix64(ref_crc ^ cpu_ref[i]);
        if (mapped[i] != cpu_ref[i]) mismatches++;
    }
    p_vkUnmapMemory(dev, mem);

    qsort(frame_ms, (size_t)frames, sizeof(double), cmp_double);
    printf("VK_COMPUTE status=%s frames=%d dispatches=%d pipe_ms=%.3f p50_ms=%.3f p95_ms=%.3f p99_ms=%.3f max_ms=%.3f mismatches=%u gpu_crc=%016llx ref_crc=%016llx\n",
           mismatches == 0 ? "PASS" : "FAIL",
           frames, frames * dispatches_per_frame, pipe_ms,
           percentile(frame_ms, frames, 50.0),
           percentile(frame_ms, frames, 95.0),
           percentile(frame_ms, frames, 99.0),
           frame_ms[frames - 1],
           mismatches,
           (unsigned long long)gpu_crc,
           (unsigned long long)ref_crc);

    free(frame_ms);
    free(cpu_ref);
    p_vkDestroyFence(dev, fence, NULL);
    p_vkDestroyCommandPool(dev, cpool, NULL);
    p_vkDestroyDescriptorPool(dev, dpool, NULL);
    p_vkDestroyPipeline(dev, pipe, NULL);
    p_vkDestroyPipelineLayout(dev, pl, NULL);
    p_vkDestroyDescriptorSetLayout(dev, dsl, NULL);
    p_vkDestroyShaderModule(dev, sm, NULL);
    p_vkFreeMemory(dev, mem, NULL);
    p_vkDestroyBuffer(dev, buf, NULL);
    p_vkDestroyDevice(dev, NULL);
    p_vkDestroyInstance(inst, NULL);
    fflush(stdout);
    return mismatches != 0 ? 5 : 0;
}
