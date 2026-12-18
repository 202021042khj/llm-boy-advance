#---------------------------------------------------------------------------------
# SIO test ROM (M2-6, docs/m2/sio-test-rom.md). Standalone: no M1 sources.
#   make -C rom/sio-test   -> rom/sio-test.gba (+ .elf, .map), objects in rom/sio-test/build/
#---------------------------------------------------------------------------------
.SUFFIXES:
ifeq ($(strip $(DEVKITARM)),)
$(error "Please set DEVKITARM in your environment. export DEVKITARM=<path to>devkitARM")
endif
include $(DEVKITARM)/gba_rules

TARGET		:= sio-test
BUILD		:= build
SOURCES		:= src
INCLUDES	:= src

ARCH	:=	-mthumb -mthumb-interwork
CFLAGS	:=	-g -Wall -Wextra -O2 -std=gnu11 -mcpu=arm7tdmi -mtune=arm7tdmi $(ARCH)
CFLAGS	+=	$(INCLUDE)
ASFLAGS	:=	-g $(ARCH)
LDFLAGS	=	-g $(ARCH) -Wl,-Map,$(OUTPUT).map
LIBS	:= -ltonc
LIBDIRS	:=	$(DEVKITPRO)/libtonc

ifneq ($(BUILD),$(notdir $(CURDIR)))
# Output goes one level up: rom/sio-test.gba
export OUTPUT	:=	$(abspath $(CURDIR)/..)/$(TARGET)
export VPATH	:=	$(foreach dir,$(SOURCES),$(CURDIR)/$(dir))
export DEPSDIR	:=	$(CURDIR)/$(BUILD)
CFILES		:=	$(foreach dir,$(SOURCES),$(notdir $(wildcard $(dir)/*.c)))
export LD	:=	$(CC)
export OFILES	:=	$(CFILES:.c=.o)
export INCLUDE	:=	$(foreach dir,$(INCLUDES),-iquote $(CURDIR)/$(dir)) \
			$(foreach dir,$(LIBDIRS),-I$(dir)/include) -I$(CURDIR)/$(BUILD)
export LIBPATHS	:=	$(foreach dir,$(LIBDIRS),-L$(dir)/lib)

.PHONY: $(BUILD) clean
$(BUILD):
	@[ -d $@ ] || mkdir -p $@
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(CURDIR)/Makefile
clean:
	@rm -fr build $(OUTPUT).elf $(OUTPUT).gba $(OUTPUT).map
else
$(OUTPUT).gba	:	$(OUTPUT).elf
$(OUTPUT).elf	:	$(OFILES)
-include $(DEPSDIR)/*.d
endif
