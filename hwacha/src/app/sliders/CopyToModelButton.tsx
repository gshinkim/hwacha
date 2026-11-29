import { useSetAtom } from "jotai";

import buttonStyles from "@/components/Button.module.css";

import { useToast } from "@/components/Toast";

import PlusIcon from "@/assets/icons/PlusIcon.svg?react";

import { copySlidersToModelAtom } from "@/globals/slider";

// TODO: add unit tests for this
const CopyToModelButton = () => {
  const { toast } = useToast();

  const copySlidersToModel = useSetAtom(copySlidersToModelAtom);

  const handleAddAsComment = async () => {
    if (!(await copySlidersToModel())) {
      toast({
        type: "warning",
        title: "Sliders unchanged",
        description:
          "Every slider is at its model value. Move one and try again.",
      });
    }
  };

  return (
    <button
      className={buttonStyles.default}
      title="Copy slider values into the model as a preset"
      onClick={() => void handleAddAsComment()}
    >
      <PlusIcon width="1em" height="1em" aria-hidden />
      Copy Slider Values to Model
    </button>
  );
};

export default CopyToModelButton;
