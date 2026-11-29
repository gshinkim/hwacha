import styles from "./AboutDialogue.module.css";
import Dialog from "@/components/Dialog";
import { NITRO_URL } from "@/nitro/engine";

export interface AboutDialogProps {
  onClose: () => void;
}

const AboutDialog = ({ onClose }: AboutDialogProps) => {
  return (
    <Dialog
      title="About Hwacha"
      description="Hwacha version, engine and credits"
      showDescription={false}
      onClose={onClose}
    >
      <div className={styles.about}>
        <img
          className={styles.emblem}
          src={`${import.meta.env.BASE_URL}favicon.png`}
          alt="Hwacha"
          width={64}
          height={64}
        />
        <p className={styles.lead}>
          Desktop systems-biology modeling and simulation on the RoadRunner
          Nitro engine.
        </p>

        <dl className={styles.facts}>
          <dt>Version</dt>
          <dd>0.1.0</dd>
          <dt>Engine</dt>
          <dd>RoadRunner Nitro (tellurium_nitro), local server {NITRO_URL}</dd>
          <dt>In-browser</dt>
          <dd>
            Antimony 3.1.1 · libSBML 5.20.4 · COPASI 4.44 · libsbmlsim 1.4.0
          </dd>
          <dt>License</dt>
          <dd>Iridium: MIT. WebIridium: no licence published upstream (see README).</dd>
        </dl>

        <p className={styles.credits}>
          Built on{" "}
          <a
            href="https://github.com/sys-bio/WebIridium"
            target="_blank"
            rel="noreferrer"
          >
            WebIridium
          </a>{" "}
          and Iridium from the Sauro Lab, University of Washington. Upstream
          development was supported by NIH grant P41EB023912 (Center for
          Reproducible Biomedical Modeling). Hwacha is an independent
          fork and is not endorsed by the upstream authors or funders.
        </p>
      </div>
    </Dialog>
  );
};

export default AboutDialog;
