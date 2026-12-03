mod common;

use common::*;
use dicom::core::{DataElement, VR};
use dicom::dicom_value;
use dicom::dictionary_std::{tags, uids};
use dicom::object::{DefaultDicomObject, FileMetaTableBuilder, InMemDicomObject};
use futures::TryStreamExt;
use std::time::Duration;

#[tokio::test]
async fn retrieves_only_the_requested_resource() -> anyhow::Result<()> {
	let config = "
        server:
          http:
            port: 0
          dimse:
            - aet: DICOM-RST
              interface: 0.0.0.0
              port: 0
        aets:
          - aet: ORTHANC
            host: 127.0.0.1
            port: ${ORTHANC_PORT}
            backend: DIMSE
            wado-rs:
              timeout: 30000
              receivers:
                - DICOM-RST
    ";

	with_test_server(config, async |client, server| {
		// A study with two series of two instances each
		let instances = [
			instance("1.2.3", "1.2.3.1", "1.2.3.1.1")?,
			instance("1.2.3", "1.2.3.1", "1.2.3.1.2")?,
			instance("1.2.3", "1.2.3.2", "1.2.3.2.1")?,
			instance("1.2.3", "1.2.3.2", "1.2.3.2.2")?,
		];
		client
			.store_instances()
			.with_instances(futures::stream::iter(instances))
			.run()
			.await?;
		moved_instances(server).await; // skip the logs of the STOW-RS request

		let study = client.retrieve_study("1.2.3");
		study.run().await?.try_collect::<Vec<_>>().await?;
		assert_eq!(moved_instances(server).await, 4);

		let series = client.retrieve_series("1.2.3", "1.2.3.2");
		series.run().await?.try_collect::<Vec<_>>().await?;
		assert_eq!(moved_instances(server).await, 2);

		let instance = client.retrieve_instance("1.2.3", "1.2.3.2", "1.2.3.2.1");
		instance.run().await?;
		assert_eq!(moved_instances(server).await, 1);

		Ok(())
	})
	.await
}

/// Counts the instances that Orthanc moved to DICOM-RST since the last call.
async fn moved_instances(server: &mut ServerProcess) -> usize {
	let logs = server.collect_logs(Duration::from_secs(2)).await;
	logs.iter()
		.filter(|line| line.contains("Received instance"))
		.count()
}

fn instance(study: &str, series: &str, instance: &str) -> anyhow::Result<DefaultDicomObject> {
	let dataset = InMemDicomObject::from_element_iter([
		DataElement::new(
			tags::SOP_CLASS_UID,
			VR::UI,
			dicom_value!(Str, uids::SECONDARY_CAPTURE_IMAGE_STORAGE),
		),
		DataElement::new(tags::STUDY_INSTANCE_UID, VR::UI, dicom_value!(Str, study)),
		DataElement::new(tags::SERIES_INSTANCE_UID, VR::UI, dicom_value!(Str, series)),
		DataElement::new(tags::SOP_INSTANCE_UID, VR::UI, dicom_value!(Str, instance)),
	]);
	let meta = FileMetaTableBuilder::new().transfer_syntax(uids::EXPLICIT_VR_LITTLE_ENDIAN);
	Ok(dataset.with_meta(meta)?)
}
