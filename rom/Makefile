#---------------------------------------------------------------------------------
.SUFFIXES:
#---------------------------------------------------------------------------------

ifeq ($(strip $(DEVKITARM)),)
$(error "Please set DEVKITARM in your environment. export DEVKITARM=<path to>devkitARM")
endif

include $(DEVKITARM)/gba_rules

#---------------------------------------------------------------------------------
# LLM Boy Advance ROM (M1 layout, see docs/m1/contracts.md)
#
#   make            -> llm-boy-advance.gba       (objects in build/)
#   make TEST=1     -> llm-boy-advance-test.gba  (objects in build-test/,
#                      -DTEST_MAILBOX -DTEST_WRAPDUMP, compiles rom/test/)
#   make clean      -> removes both
#
# gen/ is produced on the HOST by node tools/{fontconv,palgen,strgen}
# (scripts/build-rom.ps1 runs them). There is no Node in the Docker image,
# so this Makefile never generates gen/ itself.
#
# *.iwram.c files: compiled ARM + long-calls (devkitARM base_rules %.iwram.o)
# and their .text/.data are placed in IWRAM by gba_cart.ld (*iwram.*).
#---------------------------------------------------------------------------------
TEST		?= 0

#---------------------------------------------------------------------------------
# ROM header slots (spec §11.4, open items #27/#28). Replaceable; no Nintendo marks.
#   HEADER_LOGO=zero (default, distribution + emulator): header 0x04-0x9F is all zero.
#                    mGBA boots without the BIOS logo check.
#   HEADER_LOGO=fill: gbafix writes the BIOS boot bitmap. Real-hardware flashing only,
#                    built locally by the user; never distributed.
#---------------------------------------------------------------------------------
HEADER_LOGO	?= zero
LBA_TITLE	?= LLMBA
LBA_CODE	?= 0LBA
LBA_MAKER	?= 00
LBA_VERSION	?= 1
export HEADER_LOGO LBA_TITLE LBA_CODE LBA_MAKER LBA_VERSION

ifeq ($(TEST),1)
TARGET		:= llm-boy-advance-test
BUILD		:= build-test
else
TARGET		:= llm-boy-advance
BUILD		:= build
endif

SOURCES		:= src/core src/gfx src/text src/ui src/app src/link src/llm gen
ifeq ($(TEST),1)
SOURCES		+= test
endif
INCLUDES	:= src gen
DATA		:=
MUSIC		:=

#---------------------------------------------------------------------------------
# options for code generation
#---------------------------------------------------------------------------------
ARCH	:=	-mthumb -mthumb-interwork

CFLAGS	:=	-g -Wall -Wextra -O2 -std=gnu11\
		-mcpu=arm7tdmi -mtune=arm7tdmi\
		$(ARCH)

ifeq ($(TEST),1)
CFLAGS	+=	-DTEST_MAILBOX -DTEST_WRAPDUMP
endif

CFLAGS	+=	$(INCLUDE)

CXXFLAGS	:=	$(CFLAGS) -fno-rtti -fno-exceptions

ASFLAGS	:=	-g $(ARCH)
# Map next to the ROM: rom/<TARGET>.map (test-golden.ps1 resolves symbols from it)
LDFLAGS	=	-g $(ARCH) -Wl,-Map,$(OUTPUT).map

#---------------------------------------------------------------------------------
# any extra libraries we wish to link with the project
#---------------------------------------------------------------------------------
LIBS	:= -ltonc

#---------------------------------------------------------------------------------
# list of directories containing libraries, this must be the top level containing
# include and lib
#---------------------------------------------------------------------------------
LIBDIRS	:=	$(DEVKITPRO)/libtonc

#---------------------------------------------------------------------------------
# no real need to edit anything past this point unless you need to add additional
# rules for different file extensions
#---------------------------------------------------------------------------------


ifneq ($(BUILD),$(notdir $(CURDIR)))
#---------------------------------------------------------------------------------

# gen/ must exist before building (not needed for clean).
ifeq ($(filter clean,$(MAKECMDGOALS)),)
ifeq ($(wildcard $(CURDIR)/gen/.),)
$(error rom/gen/ is missing. Generated sources come from the host: run scripts/build-rom.ps1 (it runs node tools/fontconv, tools/palgen, tools/strgen before make))
endif
endif

export OUTPUT	:=	$(CURDIR)/$(TARGET)

export VPATH	:=	$(foreach dir,$(SOURCES),$(CURDIR)/$(dir)) \
			$(foreach dir,$(DATA),$(CURDIR)/$(dir)) \
			$(foreach dir,$(GRAPHICS),$(CURDIR)/$(dir))

export DEPSDIR	:=	$(CURDIR)/$(BUILD)

CFILES		:=	$(foreach dir,$(SOURCES),$(notdir $(wildcard $(dir)/*.c)))
CPPFILES	:=	$(foreach dir,$(SOURCES),$(notdir $(wildcard $(dir)/*.cpp)))
SFILES		:=	$(foreach dir,$(SOURCES),$(notdir $(wildcard $(dir)/*.s)))
BINFILES	:=	$(foreach dir,$(DATA),$(notdir $(wildcard $(dir)/*.*)))

# Object names are flat (notdir): two sources with the same file name in
# different directories would collide. Fail early instead of linking one.
DUPFILES	:=	$(sort $(foreach f,$(CFILES) $(CPPFILES) $(SFILES),$(if $(word 2,$(filter $(f),$(CFILES) $(CPPFILES) $(SFILES))),$(f))))
ifneq ($(strip $(DUPFILES)),)
$(error duplicate source file names across rom/ directories: $(DUPFILES))
endif

ifneq ($(strip $(MUSIC)),)
	export AUDIOFILES	:=	$(foreach dir,$(notdir $(wildcard $(MUSIC)/*.*)),$(CURDIR)/$(MUSIC)/$(dir))
	BINFILES += soundbank.bin
endif

#---------------------------------------------------------------------------------
# use CXX for linking C++ projects, CC for standard C
#---------------------------------------------------------------------------------
ifeq ($(strip $(CPPFILES)),)
#---------------------------------------------------------------------------------
	export LD	:=	$(CC)
#---------------------------------------------------------------------------------
else
#---------------------------------------------------------------------------------
	export LD	:=	$(CXX)
#---------------------------------------------------------------------------------
endif
#---------------------------------------------------------------------------------

export OFILES_BIN := $(addsuffix .o,$(BINFILES))

export OFILES_SOURCES := $(CPPFILES:.cpp=.o) $(CFILES:.c=.o) $(SFILES:.s=.o)

export OFILES := $(OFILES_BIN) $(OFILES_SOURCES)

export HFILES := $(addsuffix .h,$(subst .,_,$(BINFILES)))

export INCLUDE	:=	$(foreach dir,$(INCLUDES),-iquote $(CURDIR)/$(dir)) \
					$(foreach dir,$(LIBDIRS),-I$(dir)/include) \
					-I$(CURDIR)/$(BUILD)

export LIBPATHS	:=	$(foreach dir,$(LIBDIRS),-L$(dir)/lib)

.PHONY: $(BUILD) clean

#---------------------------------------------------------------------------------
$(BUILD):
	@[ -d $@ ] || mkdir -p $@
	@$(MAKE) --no-print-directory -C $(BUILD) -f $(CURDIR)/Makefile TEST=$(TEST)

#---------------------------------------------------------------------------------
clean:
	@echo clean ...
	@rm -fr build build-test \
		llm-boy-advance.elf llm-boy-advance.gba llm-boy-advance.map \
		llm-boy-advance-test.elf llm-boy-advance-test.gba llm-boy-advance-test.map


#---------------------------------------------------------------------------------
else

#---------------------------------------------------------------------------------
# main targets
#---------------------------------------------------------------------------------

$(OUTPUT).gba	:	$(OUTPUT).elf

# Overrides gba_rules' %.gba: same objcopy + gbafix, then the logo policy (HEADER_LOGO).
# The header complement (0xBD) covers 0xA0-0xBC only, so zeroing 0x04-0x9F keeps it valid.
%.gba: %.elf
	$(SILENTCMD)$(OBJCOPY) -O binary $< $@
	@echo built ... $(notdir $@)
	$(SILENTCMD)gbafix $@ -t$(LBA_TITLE) -c$(LBA_CODE) -m$(LBA_MAKER) -r$(LBA_VERSION)
ifeq ($(HEADER_LOGO),zero)
	$(SILENTCMD)dd if=/dev/zero of=$@ bs=1 seek=4 count=156 conv=notrunc status=none
	@echo header logo 0x04-0x9F zeroed
else ifneq ($(HEADER_LOGO),fill)
	$(error HEADER_LOGO must be zero or fill)
endif

$(OUTPUT).elf	:	$(OFILES)

$(OFILES_SOURCES) : $(HFILES)

#---------------------------------------------------------------------------------
# The bin2o rule should be copied and modified
# for each extension used in the data directories
#---------------------------------------------------------------------------------

#---------------------------------------------------------------------------------
# rule to build soundbank from music files
#---------------------------------------------------------------------------------
soundbank.bin soundbank.h : $(AUDIOFILES)
#---------------------------------------------------------------------------------
	@mmutil $^ -osoundbank.bin -hsoundbank.h

#---------------------------------------------------------------------------------
# This rule links in binary data with the .bin extension
#---------------------------------------------------------------------------------
%.bin.o	%_bin.h :	%.bin
#---------------------------------------------------------------------------------
	@echo $(notdir $<)
	@$(bin2o)


-include $(DEPSDIR)/*.d
#---------------------------------------------------------------------------------------
endif
#---------------------------------------------------------------------------------------
